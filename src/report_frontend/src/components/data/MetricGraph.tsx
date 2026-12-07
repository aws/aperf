import React from "react";
import { TimeSeriesData, TimeSeriesMetricProps } from "../../definitions/types";
import { useReportState } from "../ReportStateProvider";
import { CPU_DATA_TYPES, PROCESSED_DATA, RUNS } from "../../definitions/data-config";
import Plot from "react-plotly.js";
import { Button, Popover, SpaceBetween } from "@cloudscape-design/components";
import {
  getSeriesTimes,
  getSeriesTrace,
  getTimeSeriesMetricUnit,
  shouldShowCpuSeries,
  useSeriesValues,
} from "../../utils/utils";
import { DataUnavailableBox, MetricDecodingStatusBox } from "./StatusBoxes";
import MetricGraph from "./MetricGraph";
import { DATA_DESCRIPTIONS } from "../../definitions/data-descriptions";
import MetricStatsDisplay from "./MetricStatsDisplay";

/**
 * This component renders a single metric graph of a particular time series metric of an APerf run.
 */
export default function (props: TimeSeriesMetricProps) {
  const { selectedCpusPerRun, darkMode, combineGraphs, showUtcTime } = useReportState();
  // Combined graphs lock the time axis to seconds since start
  const utc = showUtcTime && !combineGraphs;
  const values = useSeriesValues(props.dataType, props.metricName, [props.runName]);

  const metric = (PROCESSED_DATA[props.dataType].runs[props.runName] as TimeSeriesData)?.metrics[props.metricName];
  if (metric === undefined) {
    return <DataUnavailableBox dataType={props.dataType} runName={props.runName} />;
  }
  if (!(values instanceof Map)) {
    return <MetricDecodingStatusBox error={values} />;
  }

  const isCpuDataType = CPU_DATA_TYPES.includes(props.dataType);
  const { aggregate, cpus } = selectedCpusPerRun[props.runName];
  const times = getSeriesTimes(props.dataType, props.runName, utc);
  const seriesValues = values.get(props.runName);
  const seriesData = metric.series.map((seriesName, i) =>
    getSeriesTrace(
      seriesName,
      times,
      seriesValues[i],
      isCpuDataType && !shouldShowCpuSeries(seriesName, i === metric.default_stats_series_idx, aggregate, cpus)
        ? "legendonly"
        : true,
    ),
  );

  return (
    <Plot
      data={seriesData}
      layout={{
        xaxis: {
          title: utc ? "Time (UTC)" : "Seconds",
          type: utc ? "date" : "linear",
          hoverformat: utc ? "%H:%M:%S.%L" : ".3f",
          tickformat: utc ? "%H:%M:%S\n%b %d, %Y" : undefined,
          gridcolor: darkMode ? "#404040" : "#e0e0e0",
        },
        yaxis: {
          title: getTimeSeriesMetricUnit(props.dataType, props.metricName),
          tickformatstops: [
            {
              dtickrange: [null, 1],
              value: ".2~f",
            },
            {
              dtickrange: [1, null],
              value: ".2~s",
            },
          ],
          range: metric.value_range,
          gridcolor: darkMode ? "#404040" : "#e0e0e0",
        },
        autosize: true,
        paper_bgcolor: darkMode ? "#171D25" : "#ffffff",
        plot_bgcolor: darkMode ? "#171D25" : "#ffffff",
        font: { color: darkMode ? "#ffffff" : "#000000" },
        margin: { t: 30, b: 50 },
        showlegend: true,
      }}
      style={{ width: "100%", height: "100%" }}
      useResizeHandler
    />
  );
}

/**
 * This component renders a quick preview of a metric and the same metric in the base run.
 */
export function MetricGraphsPopover(props: TimeSeriesMetricProps) {
  const runsInScope = [props.runName];
  if (RUNS[0] != props.runName) {
    runsInScope.push(RUNS[0]);
  }

  const content = (
    <SpaceBetween size={"s"}>
      {runsInScope.map((runName) => (
        <SpaceBetween size={"xxs"}>
          {runName == props.runName && <b>{runName}</b>}
          {runName != props.runName && (
            <span>
              {runName}
              {" (Base run)"}
            </span>
          )}
          <MetricStatsDisplay dataType={props.dataType} runName={runName} metricName={props.metricName} />
          <MetricGraph dataType={props.dataType} runName={runName} metricName={props.metricName} key={props.dataType} />
        </SpaceBetween>
      ))}
    </SpaceBetween>
  );

  return (
    <Popover
      triggerType={"custom"}
      wrapTriggerText={false}
      position={"left"}
      size={"large"}
      fixedWidth
      header={`[${DATA_DESCRIPTIONS[props.dataType].readableName}] ${props.metricName}`}
      content={content}
    >
      <div title={"Preview the metric graph."} style={{ display: "inline-block" }}>
        <Button ariaLabel={`Preview graph for ${props.metricName}`} iconName={"zoom-in"} variant={"icon"} />
      </div>
    </Popover>
  );
}
