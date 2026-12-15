import { KeyValuePairs, KeyValuePairsProps, Popover } from "@cloudscape-design/components";
import { PROCESSED_DATA } from "../../definitions/data-config";
import { KeyValueData } from "../../definitions/types";
import React from "react";
import Header from "@cloudscape-design/components/header";
import { DataUnavailableBox } from "./StatusBoxes";

const SYSTEM_INFO_ITEMS_CACHE = new Map<string, KeyValuePairsProps.Item[]>();

const SYSTEM_INFO_KEY_ORDER = [
  "Instance Type",
  "CPUs",
  "System Name",
  "OS Version",
  "Kernel Version",
  "Region",
  "Instance ID",
  "AMI ID",
  "Hostname",
  "Local Hostname",
  "Page Size",
  "Perf Event Mux Interval",
  "Collection Start",
  "Collection End",
];

function getSortRank(label: string): number {
  const rank = SYSTEM_INFO_KEY_ORDER.indexOf(label);
  return rank == -1 ? SYSTEM_INFO_KEY_ORDER.length : rank;
}

export function RunHeader(props: { runName: string }) {
  return (
    <Popover position={"top"} size={"large"} content={<RunSystemInfo runName={props.runName} />}>
      <Header variant={"h3"}>{props.runName}</Header>
    </Popover>
  );
}

export function RunSystemInfo(props: { runName: string }) {
  const curRunSystemInfo = (PROCESSED_DATA["systeminfo"].runs[props.runName] as KeyValueData)?.key_value_groups[""]
    ?.key_values;

  if (curRunSystemInfo == undefined) {
    return <DataUnavailableBox dataType={"systeminfo"} runName={props.runName} />;
  }

  let keyValueItems: KeyValuePairsProps.Item[];
  if (SYSTEM_INFO_ITEMS_CACHE.has(props.runName)) {
    keyValueItems = SYSTEM_INFO_ITEMS_CACHE.get(props.runName);
  } else {
    keyValueItems = [];
    for (const systemInfoKey in curRunSystemInfo) {
      keyValueItems.push({
        label: systemInfoKey,
        value: curRunSystemInfo[systemInfoKey],
      });
    }
    keyValueItems.sort((a: KeyValuePairsProps.Pair, b: KeyValuePairsProps.Pair) => {
      const labelA = a.label as string;
      const labelB = b.label as string;
      return getSortRank(labelA) - getSortRank(labelB) || labelA.localeCompare(labelB);
    });
    SYSTEM_INFO_ITEMS_CACHE.set(props.runName, keyValueItems);
  }

  return <KeyValuePairs columns={4} items={keyValueItems} />;
}
