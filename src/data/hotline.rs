extern crate ctor;

use crate::data::common::data_formats::{AperfData, Graph, GraphData, GraphGroup};
use crate::data::Data;
use crate::data::ProcessData;
use crate::data_processing::ReportParams;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
use {crate::data::CollectData, crate::data_collection::InitParams};

#[cfg(feature = "hotline")]
use {
    crate::data::common::utils::get_sub_process_duration_seconds,
    crate::data::common::PMU_DEVICES_DIR,
    crate::register_sub_process_pid,
    crate::PDError,
    libc::{_exit, fork, geteuid, killpg, setpgid, waitpid, SIGTERM},
    log::info,
    std::{
        ffi::CString,
        os::raw::{c_char, c_int},
        panic,
        path::Path,
    },
};

#[cfg(feature = "hotline")]
extern "C" {
    fn hotline(argc: c_int, argv: *const *const i8) -> c_int;
    fn deserialize_maps(argc: c_int, argv: *const *const i8) -> c_int;
}

/// Returns Hotline's unmet preconditions.
#[cfg(feature = "hotline")]
pub fn check_preconditions() -> Vec<&'static str> {
    let mut unmet = Vec::new();

    // Check root privileges
    let euid = unsafe { geteuid() } == 0;
    if !euid {
        unmet.push("not running as root (run with sudo)");
    }

    // Check for the SPE PMU, which exists only when SPE is usable: on a metal instance, with the
    // SPE driver loaded, and with KPTI off
    if !Path::new(PMU_DEVICES_DIR).join("arm_spe_0").exists() {
        unmet.push("no ARM SPE PMU (arm_spe_0, see \"Building with Hotline\" in the README)");
    }

    unmet
}

pub mod hotline_reports {
    pub struct ReportConfig<'a> {
        pub table_id: &'a str,
        pub filename: &'a str,
    }

    pub const REPORT_CONFIGS: [ReportConfig; 5] = [
        ReportConfig {
            table_id: "completion_node",
            filename: "hotline_lat_map_completion_report.csv",
        },
        ReportConfig {
            table_id: "execution_latency",
            filename: "hotline_lat_map_exec_report.csv",
        },
        ReportConfig {
            table_id: "issue_latency",
            filename: "hotline_lat_map_issue_report.csv",
        },
        ReportConfig {
            table_id: "translation_latency",
            filename: "hotline_lat_map_translation_report.csv",
        },
        ReportConfig {
            table_id: "branch",
            filename: "hotline_bmiss_map.csv",
        },
    ];
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct HotlineRaw {
    pid: i32,
    launched: bool,
}

#[cfg(target_os = "linux")]
impl HotlineRaw {
    pub fn new() -> Self {
        HotlineRaw {
            pid: 0,
            launched: false,
        }
    }
}

#[cfg(target_os = "linux")]
impl CollectData for HotlineRaw {
    #[cfg(feature = "hotline")]
    fn prepare_data_collector(&mut self, init_params: &InitParams) -> Result<()> {
        let unmet = check_preconditions();
        if !unmet.is_empty() {
            return Err(PDError::DependencyError(format!(
                "Insufficient preconditions for Hotline: {}",
                unmet.join("; ")
            ))
            .into());
        }
        info!("Starting hotline");

        let args = vec![
            CString::new("hotline").unwrap(),
            CString::new("--wakeup_period").unwrap(),
            CString::new(init_params.interval.to_string()).unwrap(),
            CString::new("--hotline_frequency").unwrap(),
            CString::new(init_params.hotline_frequency.to_string()).unwrap(),
            CString::new("--timeout").unwrap(),
            CString::new(get_sub_process_duration_seconds(init_params).to_string()).unwrap(),
            CString::new("--data_dir").unwrap(),
            CString::new(init_params.run_data_dir.to_str().unwrap()).unwrap(),
        ];

        let argv: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).collect();

        unsafe {
            match fork() {
                -1 => Err(PDError::DependencyError(
                    "Failed to fork the Hotline process".to_string(),
                )
                .into()),
                0 => {
                    // Child process
                    if setpgid(0, 0) == -1 {
                        eprintln!("Failed to set process group");
                        _exit(1);
                    }

                    // Setup signal handlers
                    let mut sigset = std::mem::MaybeUninit::uninit();
                    libc::sigemptyset(sigset.as_mut_ptr());
                    libc::sigaddset(sigset.as_mut_ptr(), SIGTERM);
                    libc::sigprocmask(libc::SIG_UNBLOCK, sigset.as_ptr(), std::ptr::null_mut());

                    let result = hotline(args.len() as c_int, argv.as_ptr() as *const *const i8);
                    _exit(result);
                }
                pid => {
                    // Parent process
                    self.pid = pid;
                    self.launched = true;
                    register_sub_process_pid(pid as u32);
                    Ok(())
                }
            }
        }
    }

    fn collect_data(&mut self, _init_params: &InitParams) -> Result<()> {
        Ok(())
    }

    #[cfg(feature = "hotline")]
    fn finish_data_collection(&mut self, init_params: &InitParams) -> Result<()> {
        if !self.launched {
            return Ok(());
        }

        unsafe {
            // Send SIGTERM to the process group
            if killpg(self.pid, SIGTERM) == -1 {
                let err = std::io::Error::last_os_error();
                eprintln!("Warning: Failed to kill process group: {}", err);
            }

            // Wait for the child process to finish
            let mut status: c_int = 0;
            match waitpid(self.pid, &mut status, 0) {
                -1 => {
                    let err = std::io::Error::last_os_error();
                    eprintln!("Warning: Failed to wait for child process: {}", err);
                }
                _ => {
                    if !libc::WIFEXITED(status) && !libc::WIFSIGNALED(status) {
                        return Err(anyhow::anyhow!("Child process terminated abnormally"));
                    }
                }
            }
        }

        // Child process has been completely killed. Now we can process the serialized data.
        let args = vec![
            CString::new("hotline").unwrap(),
            CString::new("--num_to_report").unwrap(),
            CString::new(init_params.num_to_report.to_string()).unwrap(),
            CString::new("--data_dir").unwrap(),
            CString::new(init_params.run_data_dir.to_str().unwrap()).unwrap(),
        ];

        let argv: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).collect();

        // Run deserialize_maps in a child process
        unsafe {
            match fork() {
                -1 => {
                    eprintln!("Fork failed");
                }
                0 => {
                    // Child process
                    let result = panic::catch_unwind(panic::AssertUnwindSafe(|| {
                        deserialize_maps(args.len() as c_int, argv.as_ptr() as *mut *const i8);
                    }));
                    match result {
                        Ok(_) => _exit(0),
                        Err(_) => _exit(1),
                    }
                }
                pid => {
                    // Parent process
                    let mut status: c_int = 0;
                    if waitpid(pid, &mut status, 0) == -1 {
                        eprintln!("Failed to wait for deserialize_maps process");
                    }
                }
            }
        }
        Ok(())
    }

    fn is_hotline() -> bool {
        true
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Hotline;

impl Hotline {
    pub fn new() -> Self {
        Hotline
    }
}

impl ProcessData for Hotline {
    fn process_raw_data(
        &mut self,
        report_params: &ReportParams,
        _raw_data: Vec<Data>,
    ) -> Result<AperfData> {
        use crate::data::hotline::hotline_reports::REPORT_CONFIGS;

        // TODO: GraphData is a temporary format used here only to ship pre-rendered HTML
        //       tables to the frontend.
        let mut graph_data = GraphData::default();

        for config in REPORT_CONFIGS {
            let Ok(csv_string) =
                fs::read_to_string(report_params.run_data_dir.join(config.filename))
            else {
                // Leave out a table Hotline didn't write
                continue;
            };
            let table_html = csv_to_html::convert(&csv_string, &b',', &true);

            // Use relative path to CSS file
            let full_html = format!(
                r#"<!DOCTYPE html>
                <html lang="en">
                <head>
                    <meta charset="UTF-8">
                    <meta name="viewport" content="width=device-width, initial-scale=1.0">
                    <style>
                        table {{ background-color: #f5f5f5; border-collapse: collapse; width: 100%; table-layout: fixed; font-family: monospace; font-size: 12px; }}
                        th, td {{ border: 1px solid #ccc; padding: 2px 4px; text-align: left; word-break: break-word; }}
                        th {{ background-color: #f2f2f2; position: sticky; top: 0; }}
                    </style>
                </head>
                <body>
                    {}
                </body>
                </html>"#,
                table_html
            );

            let relative_dest_path = PathBuf::from("data/js").join(format!(
                "{}_{}.html",
                report_params.run_name, config.table_id
            ));
            let dest_path = report_params.report_dir.join(relative_dest_path.clone());
            let mut file = File::create(dest_path)?;
            file.write_all(full_html.as_bytes())?;

            let mut graph_group = GraphGroup::default();
            graph_group.group_name = config.table_id.to_string();
            graph_group.graphs.insert(
                String::new(),
                Graph::new(
                    format!("{}_table", config.table_id),
                    relative_dest_path.into_os_string().into_string().unwrap(),
                    None,
                ),
            );

            graph_data.graph_groups.push(graph_group);
        }

        Ok(AperfData::Graph(graph_data))
    }
}
