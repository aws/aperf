use std::cmp::Ordering;
use std::sync::OnceLock;

/// The CPU architecture endings of kernel versions.
const ARCH_SUFFIXES: [&str; 4] = [".aarch64", ".x86_64", "-arm64", "-amd64"];

/// A version as its leading numbers and the rest, such as 6.12.120 and "-145.219.amzn2023" for
/// the kernel version "6.12.120-145.219.amzn2023.aarch64". APerf should use this struct for
/// all version comparsions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    numbers: Vec<u64>,
    suffix: String,
}

impl Version {
    pub fn new(version: &str) -> Self {
        let suffix_start = version
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(version.len());
        let (numbers, suffix) = version.split_at(suffix_start);
        let numbers = numbers
            .split('.')
            .map_while(|number| number.parse().ok())
            .collect();
        let suffix = ARCH_SUFFIXES
            .into_iter()
            .find_map(|arch| suffix.strip_suffix(arch))
            .unwrap_or(suffix);
        Version {
            numbers,
            suffix: suffix.to_string(),
        }
    }

    /// The version of the running kernel (cached).
    #[cfg(target_os = "linux")]
    pub fn current_kernel() -> &'static Self {
        static CURRENT_KERNEL: OnceLock<Version> = OnceLock::new();
        CURRENT_KERNEL
            .get_or_init(|| Self::new(&rustix::system::uname().release().to_string_lossy()))
    }

    /// The version of this APerf (cached).
    pub fn current_aperf() -> &'static Self {
        static CURRENT_APERF: OnceLock<Version> = OnceLock::new();
        CURRENT_APERF.get_or_init(|| Self::new(env!("CARGO_PKG_VERSION")))
    }

    /// Whether the version is larger than or equal to the minimum. Only the numbers are used
    /// for comparison.
    pub fn at_least(&self, minimum: &str) -> bool {
        self.compare(minimum).is_some_and(Ordering::is_ge)
    }

    /// Whether the version is less than or equal to the maximum. Only the numbers are used
    /// for comparison.
    pub fn at_most(&self, maximum: &str) -> bool {
        self.compare(maximum).is_some_and(Ordering::is_le)
    }

    /// The N of a release candidate "-rcN", such as 3 for "6.18.0-rc3+".
    pub fn release_candidate(&self) -> Option<u64> {
        self.suffix
            .strip_prefix("-rc")?
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()
    }

    fn compare(&self, bound: &str) -> Option<Ordering> {
        if self.numbers.is_empty() {
            return None;
        }
        let bound = Version::new(bound).numbers;
        // A missing number is conuted as 0.
        let numbers = (0..bound.len()).map(|i| self.numbers.get(i).copied().unwrap_or(0));
        Some(numbers.cmp(bound))
    }
}

#[cfg(test)]
mod tests {
    use super::Version;

    #[test]
    fn test_at_least_and_at_most() {
        let kernel = Version::new("6.12.120-145.219.amzn2023.aarch64");
        assert!(kernel.at_least("5.12"));
        assert!(kernel.at_least("6.12.120"));
        assert!(!kernel.at_least("6.12.121"));
        assert!(!kernel.at_least("7"));
        assert!(kernel.at_most("6.12"));
        assert!(kernel.at_most("6.12.120"));
        assert!(!kernel.at_most("6.11"));

        // A distribution suffix doesn't make a version older, unlike in semantic versioning
        for (version, minimum) in [
            ("6.2.0-1018-aws", "6.2.0"),
            ("6.1.0-27-cloud-arm64", "6.1.0"),
            ("6.4.0-150600.23.25-default", "6.4.0"),
            ("5.14.0-503.15.1.el9_5.x86_64", "5.14.0"),
            ("6.11.4-301.fc41.aarch64", "6.11.4"),
            ("6.18.0-rc3+", "6.18"),
        ] {
            assert!(Version::new(version).at_least(minimum), "{version}");
        }
        assert!(!Version::new("5.10.230-223.885.amzn2.aarch64").at_least("5.12"));

        // A missing number counts as 0
        assert!(Version::new("7").at_least("7.0"));
        assert!(!Version::new("6.2").at_least("6.2.1"));

        // perf, APerf and Java versions
        assert!(Version::new("6.1.193-244.421.amzn2023.aarch64").at_least("5.12"));
        assert!(Version::new("1.3.1").at_most("1.3"));
        assert!(Version::new("21.0.5+11-LTS").at_least("21"));

        // A version without numbers is neither
        let unknown = Version::new("unknown");
        assert!(!unknown.at_least("0"));
        assert!(!unknown.at_most("99"));
        assert!(!Version::new("").at_least("0"));
    }

    #[test]
    fn test_release_candidate() {
        assert_eq!(Version::new("6.18.0-rc3+").release_candidate(), Some(3));
        assert_eq!(Version::new("6.12.0-rc1").release_candidate(), Some(1));
        assert_eq!(Version::new("7.0.0").release_candidate(), None);
        let kernel = Version::new("6.12.120-145.219.amzn2023.aarch64");
        assert_eq!(kernel.release_candidate(), None);
    }

    #[test]
    fn test_equal_without_cpu_architecture() {
        let same = |a: &str, b: &str| Version::new(a) == Version::new(b);
        assert!(same(
            "6.12.120-145.219.amzn2023.aarch64",
            "6.12.120-145.219.amzn2023.x86_64"
        ));
        assert!(same(
            "5.14.0-503.15.1.el9_5.aarch64",
            "5.14.0-503.15.1.el9_5.x86_64"
        ));
        assert!(same("6.1.0-27-cloud-arm64", "6.1.0-27-cloud-amd64"));
        assert!(same("6.8.0-1021-aws", "6.8.0-1021-aws"));

        // Another release, build or flavor is still different
        let kernel = "6.12.120-145.219.amzn2023.aarch64";
        assert!(!same(kernel, "6.12.121-145.219.amzn2023.aarch64"));
        assert!(!same(kernel, "6.12.120-146.220.amzn2023.x86_64"));
        assert!(!same("6.1.0-27-cloud-arm64", "6.1.0-27-amd64"));
        assert!(!same("6.12.0-rc1", "6.12.0"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn test_current_kernel() {
        assert!(Version::current_kernel().at_least("3"));
    }
}
