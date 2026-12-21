import React from "react";
import { PackedProfile } from "../../../definitions/types";
import { inflate } from "../../../utils/utils";
import { getFrameType } from "./colors";

// --- Profile decoding ---

/**
 * A profile decoded into flat arrays. Node ids follow the depth-first order of the report, so a
 * parent always precedes its children.
 */
export interface DecodedProfile {
  readonly numNodes: number;
  readonly numBlocks: number;
  /** Frame names, indexed by frame id */
  readonly frames: string[];
  /** Frame id of every node */
  readonly nodeFrames: Uint32Array;
  /** Depth of every node */
  readonly nodeDepths: Uint32Array;
  /** Parent of every node, -1 for the root */
  readonly parents: Int32Array;
  /** The children of node n are childIds[childOffsets[n]] to childIds[childOffsets[n + 1] - 1] */
  readonly childOffsets: Uint32Array;
  readonly childIds: Uint32Array;
  /** The leaf nodes and counts of all thread states; those of block b are at [blockOffsets[b], blockOffsets[b + 1]) */
  readonly blockOffsets: Uint32Array;
  readonly blockNodes: Uint32Array;
  /** Exact counts, in a Float64Array if one needs more than 32 bits, as off-CPU microseconds can */
  readonly blockCounts: Uint32Array | Float64Array;
  /** Total samples of every block */
  readonly blockTotals: number[];
}

const decodedProfiles = new WeakMap<PackedProfile, Promise<DecodedProfile>>();

/** Decode a packed profile of the report into flat arrays (once per profile). */
export function decodeProfile(profile: PackedProfile): Promise<DecodedProfile> {
  let decoded = decodedProfiles.get(profile);
  if (!decoded) {
    decoded = inflate(profile.data).then((stream) => decodeStream(profile, new Uint8Array(stream)));
    decodedProfiles.set(profile, decoded);
  }
  return decoded;
}

// Keeps a leading BOM of a frame name, as Rust does
const textDecoder = new TextDecoder("utf-8", { ignoreBOM: true });

/** Reads LEB128 varints, and strings, from a byte stream, in order. */
class VarintReader {
  private pos = 0;

  constructor(private readonly bytes: Uint8Array) {}

  /** Read the next `count` varints. Values must fit in 32 bits. */
  read(count: number): Uint32Array {
    const bytes = this.bytes;
    const values = new Uint32Array(count);
    let pos = this.pos;
    for (let i = 0; i < count; i++) {
      let byte = bytes[pos++];
      if (byte < 0x80) {
        values[i] = byte;
        continue;
      }
      // Integer operations hold 28 bits, so a fifth byte is added with a multiplication
      let value = byte & 0x7f;
      byte = bytes[pos++];
      value |= (byte & 0x7f) << 7;
      if (byte >= 0x80) {
        byte = bytes[pos++];
        value |= (byte & 0x7f) << 14;
        if (byte >= 0x80) {
          byte = bytes[pos++];
          value |= (byte & 0x7f) << 21;
          if (byte >= 0x80) {
            byte = bytes[pos++];
            value += (byte & 0x7f) * 0x10000000;
            while (byte >= 0x80) byte = bytes[pos++];
          }
        }
      }
      values[i] = value;
    }
    this.pos = pos;
    return values;
  }

  /** Read the next `count` varints exactly, in a Float64Array if one needs more than 32 bits. */
  readCounts(count: number): Uint32Array | Float64Array {
    const bytes = this.bytes;
    let counts: Uint32Array | Float64Array = new Uint32Array(count);
    let pos = this.pos;
    for (let i = 0; i < count; i++) {
      let byte = bytes[pos++];
      let value = byte & 0x7f;
      // Multiplications keep the value exact past 32 bits, up to 2^53
      for (let scale = 0x80; byte >= 0x80; scale *= 0x80) {
        byte = bytes[pos++];
        value += (byte & 0x7f) * scale;
      }
      if (value > 0xffffffff && counts instanceof Uint32Array) counts = Float64Array.from(counts);
      counts[i] = value;
    }
    this.pos = pos;
    return counts;
  }

  /** Read the next string, of `length` UTF-8 bytes. */
  readString(length: number): string {
    const string = textDecoder.decode(this.bytes.subarray(this.pos, this.pos + length));
    this.pos += length;
    return string;
  }
}

/** Decode the inflated varint stream of a packed profile (see PackedProfile). */
function decodeStream(profile: PackedProfile, stream: Uint8Array): DecodedProfile {
  const numNodes = profile.num_nodes;
  const numBlocks = profile.num_blocks;
  const reader = new VarintReader(stream);
  const frames = Array.from(reader.read(profile.num_frames), (length) => reader.readString(length));
  const nodeFrames = reader.read(numNodes);
  const nodeDepths = reader.read(numNodes);
  const threadStates = profile.blocks_sizes.map((blocksSize) => ({
    blockOffsetDeltas: reader.read(numBlocks),
    leafNodes: reader.read(blocksSize),
    numSamples: reader.readCounts(blocksSize),
  }));

  // The parent of a node is the latest node seen one level shallower
  const parents = new Int32Array(numNodes);
  const lastNodeAtDepth: number[] = [];
  for (let nid = 0; nid < numNodes; nid++) {
    const depth = nodeDepths[nid];
    parents[nid] = depth > 0 ? lastNodeAtDepth[depth - 1] : -1;
    lastNodeAtDepth[depth] = nid;
  }

  const childOffsets = new Uint32Array(numNodes + 1);
  for (let nid = 1; nid < numNodes; nid++) childOffsets[parents[nid] + 1]++;
  for (let nid = 0; nid < numNodes; nid++) childOffsets[nid + 1] += childOffsets[nid];
  const childIds = new Uint32Array(Math.max(0, numNodes - 1));
  const nextChildSlot = childOffsets.slice(0, numNodes);
  for (let nid = 1; nid < numNodes; nid++) childIds[nextChildSlot[parents[nid]]++] = nid;

  // Merge the thread states, so that the leaf nodes of a block range are one contiguous slice
  let numBlockNodes = 0;
  for (const threadState of threadStates) numBlockNodes += threadState.leafNodes.length;
  const blockOffsets = new Uint32Array(numBlocks + 1);
  const blockNodes = new Uint32Array(numBlockNodes);
  const blockCounts = threadStates.some(({ numSamples }) => numSamples instanceof Float64Array)
    ? new Float64Array(numBlockNodes)
    : new Uint32Array(numBlockNodes);
  const blockTotals = new Array<number>(numBlocks).fill(0);
  // The index of the next leaf node of every thread state
  const nextLeafNodes = new Array<number>(threadStates.length).fill(0);
  // The index of the next leaf node in blockNodes and blockCounts
  let nextLeafNode = 0;
  for (let bi = 0; bi < numBlocks; bi++) {
    blockOffsets[bi] = nextLeafNode;
    for (let si = 0; si < threadStates.length; si++) {
      const threadState = threadStates[si];
      const end = nextLeafNodes[si] + threadState.blockOffsetDeltas[bi];
      let nid = 0;
      for (let i = nextLeafNodes[si]; i < end; i++) {
        nid += threadState.leafNodes[i];
        blockNodes[nextLeafNode] = nid;
        blockCounts[nextLeafNode] = threadState.numSamples[i];
        blockTotals[bi] += threadState.numSamples[i];
        nextLeafNode++;
      }
      nextLeafNodes[si] = end;
    }
  }
  blockOffsets[numBlocks] = nextLeafNode;

  return {
    numNodes,
    numBlocks,
    frames,
    nodeFrames,
    nodeDepths,
    parents,
    childOffsets,
    childIds,
    blockOffsets,
    blockNodes,
    blockCounts,
    blockTotals,
  };
}

/**
 * Decode a profile with decodeProfile. Returns undefined while it is decoded, or the error if it can't be.
 */
export function useDecodedProfile(profile: PackedProfile | undefined): DecodedProfile | Error | undefined {
  const [result, setResult] = React.useState<{ profile: PackedProfile; decoded: DecodedProfile | Error }>();
  React.useEffect(() => {
    if (!profile) return;
    let active = true;
    decodeProfile(profile).then(
      (decoded) => {
        if (active) setResult({ profile, decoded });
      },
      (error) => {
        if (active) setResult({ profile, decoded: error instanceof Error ? error : new Error(String(error)) });
      },
    );
    return () => {
      active = false;
    };
  }, [profile]);
  return result && result.profile === profile ? result.decoded : undefined;
}

// --- Block/sample aggregation ---

/**
 * Composite key used by the Top Functions table and aggregateByFrame
 */
export function frameKey(name: string, type: ReturnType<typeof getFrameType>): string {
  return `${name} ${type}`;
}

/** Strip the four-character frame-type suffix (`_[j]` / `_[k]` / etc.) for display. */
export function strippedFrameName(rawName: string): string {
  return getFrameType(rawName) === "native" ? rawName : rawName.slice(0, -4);
}

/**
 * Whether a Search or Filter regex matches a frame. It is tested against the name shown on
 * screen, without the type suffix, so "main$" finds ComplexApp.main_[j].
 */
export function frameMatches(re: RegExp, rawName: string): boolean {
  return re.test(strippedFrameName(rawName));
}

/** The Top Functions row name, where all unresolved frames of a frame type share one row. */
export function topFunctionName(rawName: string): string {
  const name = strippedFrameName(rawName);
  return name.startsWith("[unknown]") ? "[unknown]" : name;
}

function nodeName(profile: DecodedProfile, nid: number): string {
  return profile.frames[profile.nodeFrames[nid]] || "[unknown]";
}

/**
 * Which call-tree nodes' samples pass the Filter: a node passes when it or one of its
 * callers matches, so a filtered stack keeps everything it calls. Null without a filter.
 */
export function filteredStacks(profile: DecodedProfile, filterRe: RegExp | null): Uint8Array | null {
  if (!filterRe || profile.numNodes === 0) return null;
  const frameMatched = profile.frames.map((frame) => frameMatches(filterRe, frame || ""));
  const matched = new Uint8Array(profile.numNodes);
  // A parent precedes its children, so it is always decided first
  for (let nid = 0; nid < profile.numNodes; nid++) {
    const parent = profile.parents[nid];
    matched[nid] = (parent >= 0 && matched[parent]) || frameMatched[profile.nodeFrames[nid]] ? 1 : 0;
  }
  return matched;
}

/**
 * Total samples of every block. With `matched` (see filteredStacks), count only the samples
 * of call-tree nodes that pass the Filter.
 */
export function blockTotals(profile: DecodedProfile, matched: Uint8Array | null = null): number[] {
  if (!matched) return profile.blockTotals;
  const totals = new Array<number>(profile.numBlocks).fill(0);
  for (let bi = 0; bi < profile.numBlocks; bi++) {
    for (let i = profile.blockOffsets[bi]; i < profile.blockOffsets[bi + 1]; i++) {
      if (matched[profile.blockNodes[i]]) totals[bi] += profile.blockCounts[i];
    }
  }
  return totals;
}

/** Aggregate self samples per node from blocks in [start,end), counting only the nodes in `matched` if given */
export function computeNodeSelfSamples(
  profile: DecodedProfile,
  blockStart: number,
  blockEnd: number,
  matched: Uint8Array | null = null,
): Float64Array {
  const start = Math.min(Math.max(blockStart, 0), profile.numBlocks);
  const end = Math.min(Math.max(blockEnd, start), profile.numBlocks);
  const nodeSelf = new Float64Array(profile.numNodes);
  for (let i = profile.blockOffsets[start]; i < profile.blockOffsets[end]; i++) {
    const nid = profile.blockNodes[i];
    if (!matched || matched[nid]) nodeSelf[nid] += profile.blockCounts[i];
  }
  return nodeSelf;
}

const nodeTotalsCache = new WeakMap<Float64Array, Float64Array>();

/**
 * Total samples per node: its self samples plus the totals of all its children. Cached per `nodeSelf`,
 * since every flamegraph rebuild needs them, so neither must be modified.
 */
export function computeNodeTotals(profile: DecodedProfile, nodeSelf: Float64Array): Float64Array {
  const cached = nodeTotalsCache.get(nodeSelf);
  if (cached) return cached;
  const nodeTotal = Float64Array.from(nodeSelf);
  // Children come after their parent, so walking backwards completes every subtree before its parent
  for (let nid = profile.numNodes - 1; nid > 0; nid--) nodeTotal[profile.parents[nid]] += nodeTotal[nid];
  nodeTotalsCache.set(nodeSelf, nodeTotal);
  return nodeTotal;
}

/**
 * Compute per-frame aggregated samples for the Top Functions table.
 */
export function aggregateByFrame(
  profile: DecodedProfile,
  nodeSelf: Float64Array,
): Map<string, { self: number; total: number }> {
  const nodeTotal = computeNodeTotals(profile, nodeSelf);

  // Row of each frame_id; different frame_ids can share a row.
  const rowKeys: string[] = [];
  const rowOfKey = new Map<string, number>();
  const frameRows = new Uint32Array(profile.frames.length);
  profile.frames.forEach((frame, frameId) => {
    const rawName = frame || "[unknown]";
    const key = frameKey(topFunctionName(rawName), getFrameType(rawName));
    let row = rowOfKey.get(key);
    if (row === undefined) {
      row = rowKeys.length;
      rowOfKey.set(key, row);
      rowKeys.push(key);
    }
    frameRows[frameId] = row;
  });

  const rowSelf = new Float64Array(rowKeys.length);
  const rowTotal = new Float64Array(rowKeys.length);
  // The rows of the nodes on the path from the root to the current node, and how many times each
  // row is on that path. Nodes are in depth-first order, so the path ends at the node's depth.
  const pathRows: number[] = [];
  const rowCountOnPath = new Uint32Array(rowKeys.length);
  for (let nid = 0; nid < profile.numNodes; nid++) {
    while (pathRows.length > profile.nodeDepths[nid]) rowCountOnPath[pathRows.pop()!]--;
    const row = frameRows[profile.nodeFrames[nid]];
    rowSelf[row] += nodeSelf[nid];
    // Skip this node's total if any ancestor is in the same row, so a
    // recursive frame counts once at its outermost call site.
    if (rowCountOnPath[row] === 0) rowTotal[row] += nodeTotal[nid];
    rowCountOnPath[row]++;
    pathRows.push(row);
  }

  const byFrame = new Map<string, { self: number; total: number }>();
  rowKeys.forEach((key, row) => byFrame.set(key, { self: rowSelf[row], total: rowTotal[row] }));
  return byFrame;
}

/**
 * The total samples in `profile`, with self samples `nodeSelf`, of the call path of every node of a flamegraph,
 * matching the path by frame names: from the root in a flamegraph, from the innermost frame in a reverse one.
 * Sibling frames with the same name are counted together. Only the flamegraph's call paths are walked, not the
 * whole call tree.
 */
export function pathTotals(
  profile: DecodedProfile,
  nodeSelf: Float64Array,
  root: FlamegraphNode,
  reverse: boolean,
): Map<FlamegraphNode, number> {
  const result = new Map<FlamegraphNode, number>();
  if (reverse) {
    reversePathTotals(profile, nodeSelf, root, result);
    return result;
  }
  const total = computeNodeTotals(profile, nodeSelf);
  // The nodes of the profile with the same names from the root as the flamegraph node
  const visit = (node: FlamegraphNode, matches: number[]) => {
    for (const child of node.children) {
      const childMatches: number[] = [];
      let childTotal = 0;
      for (const nid of matches) {
        for (let c = profile.childOffsets[nid]; c < profile.childOffsets[nid + 1]; c++) {
          const cid = profile.childIds[c];
          if (nodeName(profile, cid) === child.name) {
            childMatches.push(cid);
            childTotal += total[cid];
          }
        }
      }
      result.set(child, childTotal);
      visit(child, childMatches);
    }
  };
  visit(root, [0]);
  return result;
}

/** pathTotals of a reverse flamegraph: the stacks of a node are its parent's stacks whose next frame has its name */
function reversePathTotals(
  profile: DecodedProfile,
  nodeSelf: Float64Array,
  root: FlamegraphNode,
  result: Map<FlamegraphNode, number>,
) {
  const { nameIds, nameIdOf } = frameNameIds(profile);
  // Index of the flamegraph child with a name id, while distributing the stacks of one node
  const childOfName = new Int32Array(profile.frames.length).fill(-1);

  const visit = (node: FlamegraphNode, stacks: Stacks) => {
    const children = node.children.map((child) => ({ node: child, nameId: nameIdOf.get(child.name), count: 0 }));
    children.forEach((child, i) => {
      if (child.nameId !== undefined) childOfName[child.nameId] = i;
    });
    for (let i = 0; i < stacks.names.length; i++) {
      const name = stacks.names[i];
      if (name === NO_FRAME) continue;
      const c = childOfName[name];
      if (c >= 0) children[c].count++;
    }
    const starts = new Int32Array(children.length + 1);
    children.forEach((child, i) => (starts[i + 1] = starts[i] + child.count));
    const moved = moveStacksOutwards(profile, nameIds, stacks, childOfName, starts, starts[children.length]);
    for (const child of children) if (child.nameId !== undefined) childOfName[child.nameId] = -1;
    children.forEach((child, i) => {
      const childStacks = sliceStacks(moved, starts[i], starts[i + 1]);
      let childTotal = 0;
      for (let j = 0; j < childStacks.weights.length; j++) childTotal += childStacks.weights[j];
      result.set(child.node, childTotal);
      visit(child.node, childStacks);
    });
  };
  visit(root, allStacks(profile, nodeSelf, nameIds));
}

/**
 * Match each node of a flamegraph, built from `current` with `currentSelf`, to the same stack (frame names
 * from the root, or from the innermost frame in reverse) in a baseline profile, possibly another one, and
 * return its [baseline, current] total samples. Sibling frames with the same name are counted together on
 * both sides, so a stack's counts don't depend on how its call-tree nodes split.
 */
export function matchBaselineStacks(
  root: FlamegraphNode,
  current: DecodedProfile,
  currentSelf: Float64Array,
  baseline: DecodedProfile,
  baselineSelf: Float64Array,
  reverse: boolean,
): Map<FlamegraphNode, [number, number]> {
  const base = pathTotals(baseline, baselineSelf, root, reverse);
  const result = new Map<FlamegraphNode, [number, number]>();
  for (const [node, total] of pathTotals(current, currentSelf, root, reverse)) {
    result.set(node, [base.get(node) || 0, total]);
  }
  return result;
}

/** Boxes narrower than this are not drawn, and neither are their descendants, which are never wider */
export const MIN_RENDER_WIDTH_PX = 0.5;

export interface FlamegraphNode {
  /** Identifies the node across rebuilds: its call tree node id, or its path in a reverse flamegraph */
  key: string;
  frameId: number;
  name: string;
  selfSamples: number;
  totalSamples: number;
  children: FlamegraphNode[];
  parent: FlamegraphNode | null;
  depth: number;
  x: number;
  w: number;
}

/** Horizontal view window over the flamegraph, in sample units. */
export interface FlamegraphWindow {
  readonly x: number;
  readonly w: number;
}

/**
 * What a flamegraph is built for: the canvas width, the key of the node it is zoomed into, and the
 * horizontal window within that node (null for all of it)
 */
export interface FlamegraphView {
  readonly widthPx: number;
  readonly focusKey: string | null;
  readonly window: FlamegraphWindow | null;
}

/** Name id of every frame: frames with the same name are one frame, identified by the first one's id */
function frameNameIds(profile: DecodedProfile): { nameIds: Uint32Array; nameIdOf: Map<string, number> } {
  const nameIdOf = new Map<string, number>();
  const nameIds = new Uint32Array(profile.frames.length);
  profile.frames.forEach((frame, frameId) => {
    const name = frame || "[unknown]";
    let nameId = nameIdOf.get(name);
    if (nameId === undefined) {
      nameId = frameId;
      nameIdOf.set(name, frameId);
    }
    nameIds[frameId] = nameId;
  });
  return { nameIds, nameIdOf };
}

/** The name id of a stack that has no more frames */
const NO_FRAME = 0xffffffff;

interface Stacks {
  /** Forward node of every stack's next frame outwards */
  readonly nodes: Int32Array;
  /** Name id of that frame, or NO_FRAME */
  readonly names: Uint32Array;
  /** Samples of every stack */
  readonly weights: Float64Array;
}

/** The stacks of a profile, for building reverse flamegraphs: every node with self samples. */
function allStacks(profile: DecodedProfile, self: Float64Array, nameIds: Uint32Array): Stacks {
  let numStacks = 0;
  for (let nid = 0; nid < profile.numNodes; nid++) if (self[nid] > 0) numStacks++;
  const stacks = {
    nodes: new Int32Array(numStacks),
    names: new Uint32Array(numStacks),
    weights: new Float64Array(numStacks),
  };
  for (let nid = 0, i = 0; nid < profile.numNodes; nid++) {
    if (self[nid] > 0) {
      stacks.nodes[i] = nid;
      stacks.names[i] = nid > 0 ? nameIds[profile.nodeFrames[nid]] : NO_FRAME;
      stacks.weights[i++] = self[nid];
    }
  }
  return stacks;
}

/** The stacks of `stacks` in [start, end) */
function sliceStacks(stacks: Stacks, start: number, end: number): Stacks {
  return {
    nodes: stacks.nodes.subarray(start, end),
    names: stacks.names.subarray(start, end),
    weights: stacks.weights.subarray(start, end),
  };
}

/**
 * Move the stacks of the children (`childOfName` maps a name id to a child index, or -1) one frame outwards,
 * into consecutive ranges of new arrays starting at `starts`.
 */
function moveStacksOutwards(
  profile: DecodedProfile,
  nameIds: Uint32Array,
  stacks: Stacks,
  childOfName: Int32Array,
  starts: Int32Array,
  numEntries: number,
): Stacks {
  const { nodeFrames, parents } = profile;
  const moved = {
    nodes: new Int32Array(numEntries),
    names: new Uint32Array(numEntries),
    weights: new Float64Array(numEntries),
  };
  const fill = starts.slice();
  for (let i = 0; i < stacks.names.length; i++) {
    const name = stacks.names[i];
    if (name === NO_FRAME) continue;
    const c = childOfName[name];
    if (c < 0) continue;
    const pos = fill[c]++;
    const parent = parents[stacks.nodes[i]];
    moved.nodes[pos] = parent;
    moved.names[pos] = parent > 0 ? nameIds[nodeFrames[parent]] : NO_FRAME;
    moved.weights[pos] = stacks.weights[i];
  }
  return moved;
}

/** The fewest samples a node needs to be drawn when the view spans `viewSamples` samples (with a margin) */
function minDrawnSamples(viewSamples: number, view: FlamegraphView): number {
  return (viewSamples * MIN_RENDER_WIDTH_PX) / 2 / Math.max(view.widthPx, 1);
}

/** Whether a node at [x, x + w) overlaps the horizontal window, if there is one */
function inWindow(viewWindow: FlamegraphWindow | null, x: number, w: number): boolean {
  return !viewWindow || (x < viewWindow.x + viewWindow.w && x + w > viewWindow.x);
}

/**
 * Build a flamegraph tree from per-node self samples (see computeNodeSelfSamples), which already have the
 * Filter applied. If reverse, build inverted tree (leaf → root callers). Only the nodes that can be drawn are
 * built: the ancestors of the zoomed node, and the nodes of its subtree that are wide enough in the window.
 */
export function buildFlamegraph(
  profile: DecodedProfile,
  nodeSelf: Float64Array,
  reverse: boolean,
  view: FlamegraphView,
): FlamegraphNode | null {
  if (profile.numNodes === 0) return null;
  if (reverse) {
    return (
      buildReverseFlamegraph(profile, nodeSelf, view) ??
      buildReverseFlamegraph(profile, nodeSelf, { widthPx: view.widthPx, focusKey: null, window: null })
    );
  }
  const total = computeNodeTotals(profile, nodeSelf);
  if (total[0] === 0) return null;
  return buildForwardFlamegraph(profile, nodeSelf, total, view);
}

/**
 * Count the call paths with samples whose frame matches the search regex, and add up the samples under them
 * (nested matches count once), over the whole call tree, not only the drawn nodes.
 */
export function searchMatchStats(
  profile: DecodedProfile,
  nodeSelf: Float64Array,
  re: RegExp,
): { count: number; totalSamples: number } {
  const total = computeNodeTotals(profile, nodeSelf);
  const frameMatched = profile.frames.map((frame) => frameMatches(re, frame || "[unknown]"));
  // Whether a node or one of its ancestors matched; the root itself is never a match.
  const matched = new Uint8Array(profile.numNodes);
  let count = 0;
  let totalSamples = 0;
  for (let nid = 1; nid < profile.numNodes; nid++) {
    if (total[nid] === 0) continue;
    const ancestorMatched = matched[profile.parents[nid]];
    if (frameMatched[profile.nodeFrames[nid]]) {
      count++;
      if (!ancestorMatched) totalSamples += total[nid];
      matched[nid] = 1;
    } else {
      matched[nid] = ancestorMatched;
    }
  }
  return { count, totalSamples };
}

function buildForwardFlamegraph(
  profile: DecodedProfile,
  self: Float64Array,
  total: Float64Array,
  view: FlamegraphView,
): FlamegraphNode {
  // The zoomed node (the root if not zoomed) and its ancestors
  let focusId = view.focusKey === null ? 0 : Number(view.focusKey);
  let viewWindow = view.window;
  if (!(focusId >= 0 && focusId < profile.numNodes && total[focusId] > 0)) {
    focusId = 0;
    viewWindow = null;
  }
  const focusPath = new Set<number>();
  for (let nid = focusId; nid > 0; nid = profile.parents[nid]) focusPath.add(nid);
  const minSamples = minDrawnSamples(viewWindow ? viewWindow.w : total[focusId], view);

  function buildNode(
    nodeId: number,
    depth: number,
    x: number,
    parent: FlamegraphNode | null,
    inFocus: boolean,
  ): FlamegraphNode {
    const result: FlamegraphNode = {
      key: String(nodeId),
      frameId: profile.nodeFrames[nodeId],
      name: nodeName(profile, nodeId),
      selfSamples: self[nodeId],
      totalSamples: total[nodeId],
      children: [],
      parent,
      depth,
      x,
      w: total[nodeId],
    };

    const childEntries: { id: number; total: number }[] = [];
    for (let c = profile.childOffsets[nodeId]; c < profile.childOffsets[nodeId + 1]; c++) {
      const cid = profile.childIds[c];
      if (total[cid] > 0) childEntries.push({ id: cid, total: total[cid] });
    }
    // Equal totals keep the frame id order
    childEntries.sort((a, b) => b.total - a.total || profile.nodeFrames[a.id] - profile.nodeFrames[b.id]);
    let childX = x;
    for (const child of childEntries) {
      // Outside the zoomed subtree, only the path to the zoomed node is drawn
      const childInFocus = inFocus || child.id === focusId;
      const drawn = childInFocus
        ? child.total >= minSamples && inWindow(viewWindow, childX, child.total)
        : focusPath.has(child.id);
      if (drawn) result.children.push(buildNode(child.id, depth + 1, childX, result, childInFocus));
      childX += child.total;
    }
    return result;
  }
  return buildNode(0, 0, 0, null, focusId === 0);
}

/**
 * Build the reverse flamegraph, whose root's children are the innermost frames of the stacks. A reverse node
 * stands for the stacks whose innermost frames are its path, and is built level by level: its children
 * group its stacks by their next frame outwards. Returns null if the zoomed node does not exist.
 */
function buildReverseFlamegraph(
  profile: DecodedProfile,
  self: Float64Array,
  view: FlamegraphView,
): FlamegraphNode | null {
  const { nameIds } = frameNameIds(profile);
  const stacks = allStacks(profile, self, nameIds);
  let rootTotal = 0;
  for (let i = 0; i < stacks.weights.length; i++) rootTotal += stacks.weights[i];
  if (rootTotal === 0) return null;

  let focusFound = view.focusKey === null || view.focusKey === "";
  // Per name id, while grouping the stacks of one node: samples, stacks, and index of the built child
  const groupTotal = new Float64Array(profile.frames.length);
  const groupCount = new Int32Array(profile.frames.length);
  const groupChild = new Int32Array(profile.frames.length).fill(-1);

  function buildNode(
    key: string,
    nameId: number,
    nodeStacks: Stacks,
    totalSamples: number,
    depth: number,
    x: number,
    parent: FlamegraphNode | null,
    minSamples: number,
  ): FlamegraphNode {
    const result: FlamegraphNode = {
      key,
      frameId: nameId,
      name: depth === 0 ? "[root]" : profile.frames[nameId] || "[unknown]",
      selfSamples: 0,
      totalSamples,
      children: [],
      parent,
      depth,
      x,
      w: totalSamples,
    };
    const inFocus = minSamples >= 0;

    // Group the stacks by their next frame; the stacks without one end at this node
    const { names, weights } = nodeStacks;
    const touched: number[] = [];
    for (let i = 0; i < names.length; i++) {
      const g = names[i];
      if (g === NO_FRAME) {
        result.selfSamples += weights[i];
        continue;
      }
      if (groupCount[g] === 0) touched.push(g);
      groupTotal[g] += weights[i];
      groupCount[g]++;
    }
    const children = touched.map((g) => ({ g, total: groupTotal[g], count: groupCount[g] }));
    for (const g of touched) {
      groupTotal[g] = 0;
      groupCount[g] = 0;
    }
    // The groups are in order of first appearance, and the sort is stable, so equal totals keep that order
    children.sort((a, b) => b.total - a.total);

    const built: { key: string; x: number; minSamples: number; child: (typeof children)[number] }[] = [];
    let childX = x;
    for (const child of children) {
      const childKey = `${key}/${child.g}`;
      const cx = childX;
      childX += child.total;
      let childMin = -1;
      if (inFocus) {
        if (child.total < minSamples || !inWindow(view.window, cx, child.total)) continue;
        childMin = minSamples;
      } else if (view.focusKey === childKey) {
        focusFound = true;
        childMin = minDrawnSamples(view.window ? view.window.w : child.total, view);
      } else if (!view.focusKey!.startsWith(`${childKey}/`)) {
        continue;
      }
      groupChild[child.g] = built.length;
      built.push({ key: childKey, x: cx, minSamples: childMin, child });
    }
    const starts = new Int32Array(built.length + 1);
    built.forEach((b, i) => (starts[i + 1] = starts[i] + b.child.count));
    const moved = moveStacksOutwards(profile, nameIds, nodeStacks, groupChild, starts, starts[built.length]);
    for (const b of built) groupChild[b.child.g] = -1;

    built.forEach((b, i) => {
      const childStacks = sliceStacks(moved, starts[i], starts[i + 1]);
      result.children.push(
        buildNode(b.key, b.child.g, childStacks, b.child.total, depth + 1, b.x, result, b.minSamples),
      );
    });
    return result;
  }

  const rootMin = focusFound ? minDrawnSamples(view.window ? view.window.w : rootTotal, view) : -1;
  const root = buildNode("", 0, stacks, rootTotal, 0, 0, null, rootMin);
  return focusFound ? root : null;
}

/** Flatten flamegraph tree into a list for rendering */
export function flattenFlamegraph(root: FlamegraphNode): FlamegraphNode[] {
  const result: FlamegraphNode[] = [];
  const stack = [root];
  while (stack.length > 0) {
    const node = stack.pop()!;
    result.push(node);
    for (let i = node.children.length - 1; i >= 0; i--) stack.push(node.children[i]);
  }
  return result;
}

// --- State logic hooks ---

/** Compile a regex string into a RegExp, returning null on empty or invalid input. */
export function useRegex(source: string): RegExp | null {
  return React.useMemo<RegExp | null>(() => {
    if (!source) return null;
    try {
      return new RegExp(source);
    } catch {
      return null;
    }
  }, [source]);
}

/** Track the content width of a container element via ResizeObserver. */
export function useContainerWidth(ref: React.RefObject<HTMLDivElement | null>, initial = 800): number {
  const [width, setWidth] = React.useState(initial);

  React.useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const obs = new ResizeObserver((entries) => {
      for (const entry of entries) setWidth(entry.contentRect.width);
    });
    obs.observe(el);
    return () => obs.disconnect();
  }, [ref]);

  return width;
}

/** Most cells in a heatmap column, from top to bottom. */
const HEATMAP_ROWS = 60;
/** Pixel size of a heatmap cell. */
const HEATMAP_CELL_PX = 5;
const DIVISORS_OF_60 = Array.from({ length: 60 }, (_, i) => i + 1).filter((d) => 60 % d === 0);
/** Durations of the heatmap columns: whole seconds that divide a minute, and whole minutes that divide an hour. */
const COLUMN_MS = [
  ...DIVISORS_OF_60.filter((seconds) => seconds < 60).map((seconds) => seconds * 1000),
  ...DIVISORS_OF_60.map((minutes) => minutes * 60 * 1000),
];
/** Cell durations of the zoom levels coarser than the finest one that fits, in columns of HEATMAP_ROWS cells. */
const COARSER_CELL_MS = [100, 1000, 5000, 60 * 1000];

/**
 * Most heatmap cells drawn at one zoom level, about 16 minutes at 20 ms per cell.
 * Longer recordings get coarser cells.
 */
export const MAX_HEATMAP_CELLS = 50_000;

export interface ZoomLevel {
  id: string;
  label: string;
  /** Number of blocks in a cell */
  groupSize: number;
  /** Duration of a cell */
  cellMs: number;
  /** Number of cells in a column */
  rows: number;
  /** Blocks of the first column before the first block, since columns start at multiples of their duration */
  bufferBlocksBefore: number;
  numColumns: number;
}

export interface HeatmapLayout {
  zoomLevels: ZoomLevel[];
  zoomId: string;
  setZoomId: (id: string) => void;
  zoom: ZoomLevel;
  groupSize: number;
  rowsPerCol: number;
  cellSize: number;
  heatmapGridHeight: number;
  numColumns: number;
  bufferBlocksBefore: number;
  numDataCells: number;
}

/** Format a duration for the heatmap labels, e.g. "60 ms", "3.6 s" or "5 min". */
export function formatDurationMs(ms: number): string {
  const round = (value: number) => Number(value.toFixed(3));
  if (ms < 1000) return `${round(ms)} ms`;
  if (ms < 60 * 1000) return `${round(ms / 1000)} s`;
  if (ms < 60 * 60 * 1000) return `${round(ms / (60 * 1000))} min`;
  return `${round(ms / (60 * 60 * 1000))} h`;
}

/**
 * The zoom level of columns of `columnMs`, which start at whole multiples of `columnMs` since the epoch.
 * A cell is the fewest blocks that split a column into at most HEATMAP_ROWS rows.
 */
function zoomLevel(columnMs: number, numBlocks: number, blockWidthMs: number, alignedStartTimeMs: number): ZoomLevel {
  const blocksPerColumn = columnMs / blockWidthMs;
  let groupSize = Math.ceil(blocksPerColumn / HEATMAP_ROWS);
  while (blocksPerColumn % groupSize !== 0) groupSize++;
  const cellMs = groupSize * blockWidthMs;
  const bufferBlocksBefore = (alignedStartTimeMs % columnMs) / blockWidthMs;
  return {
    id: String(columnMs),
    label: `${formatDurationMs(columnMs)} : ${formatDurationMs(cellMs)}`,
    groupSize,
    cellMs,
    rows: blocksPerColumn / groupSize,
    bufferBlocksBefore,
    numColumns: Math.ceil((bufferBlocksBefore + numBlocks) / blocksPerColumn),
  };
}

/**
 * Compute the heatmap zoom levels. The first one has the finest cells whose columns fit the container
 * width and MAX_HEATMAP_CELLS, and the others have the coarser cells of COARSER_CELL_MS. Cells are whole
 * numbers of blocks, and columns are wall-clock periods of COLUMN_MS.
 */
export function heatmapZoomLevels(
  numBlocks: number,
  blockWidthMs: number,
  alignedStartTimeMs: number,
  containerWidth: number,
): ZoomLevel[] {
  const maxColumns = Math.max(1, Math.floor(containerWidth / HEATMAP_CELL_PX));
  const level = (columnMs: number) => zoomLevel(columnMs, numBlocks, blockWidthMs, alignedStartTimeMs);
  const columnsMs = COLUMN_MS.filter((ms) => ms % blockWidthMs === 0);
  // Finest cells first, then the most rows. A width that divides no column duration gets columns of
  // HEATMAP_ROWS cells of 1 to 1000 blocks.
  const fallbackColumnsMs = [1, 2, 5, 10, 100, 1000].map((blocks) => HEATMAP_ROWS * blocks * blockWidthMs);
  const levels = (columnsMs.length > 0 ? columnsMs : fallbackColumnsMs)
    .map(level)
    .sort((a, b) => a.groupSize - b.groupSize || b.rows - a.rows);
  const fit =
    levels.find((z) => z.numColumns <= maxColumns && z.numColumns * z.rows <= MAX_HEATMAP_CELLS) ??
    levels[levels.length - 1];
  const coarser = COARSER_CELL_MS.filter((ms) => ms > fit.cellMs && ms % blockWidthMs === 0)
    .map((ms) => level(ms * HEATMAP_ROWS))
    // Skip the cells too coarse to fill a column
    .filter((z) => numBlocks >= z.rows * z.groupSize);
  return [fit, ...coarser];
}

/**
 * Compute the heatmap zoom levels and the cell layout of the current one.
 */
export function useHeatmapLayout(
  numBlocks: number,
  blockWidthMs: number,
  alignedStartTimeMs: number,
  containerWidth: number,
): HeatmapLayout {
  const zoomLevels = React.useMemo(
    () => heatmapZoomLevels(numBlocks, blockWidthMs, alignedStartTimeMs, containerWidth),
    [numBlocks, blockWidthMs, alignedStartTimeMs, containerWidth],
  );

  // Show the finest cells that fit, again whenever they change
  const fitZoomId = zoomLevels[0].id;
  const [zoomId, setZoomId] = React.useState(fitZoomId);
  React.useEffect(() => {
    setZoomId(fitZoomId);
  }, [fitZoomId]);

  const zoom = zoomLevels.find((z) => z.id === zoomId) || zoomLevels[0];

  return {
    zoomLevels,
    zoomId,
    setZoomId,
    zoom,
    groupSize: zoom.groupSize,
    rowsPerCol: zoom.rows,
    cellSize: HEATMAP_CELL_PX,
    heatmapGridHeight: zoom.rows * HEATMAP_CELL_PX,
    numColumns: zoom.numColumns,
    bufferBlocksBefore: zoom.bufferBlocksBefore,
    // One past the last cell with blocks
    numDataCells: Math.ceil((zoom.bufferBlocksBefore + numBlocks) / zoom.groupSize),
  };
}

export interface HeatmapSelectionState {
  selection: [number, number];
  setSelection: React.Dispatch<React.SetStateAction<[number, number]>>;
  baselineSelection: [number, number] | null;
  setBaselineSelection: (v: [number, number] | null) => void;
  dragStart: number | null;
  dragEnd: number | null;
  dragIsBaseline: boolean;
  setDragStart: (v: number | null) => void;
  setDragEnd: (v: number | null) => void;
  setDragIsBaseline: (v: boolean) => void;
  resetSelection: () => void;
}

/**
 * Manages selection, baseline selection, and drag state for the heatmap.
 * Publishes selection to shared context when this is the base run.
 * Snaps selection to cell boundaries on groupSize change.
 */
export function useHeatmapSelection(
  numBlocks: number,
  groupSize: number,
  bufferBlocksBefore: number,
  isBaseRun: boolean | undefined,
  setBaseRunSelection?: (v: [number, number]) => void,
): HeatmapSelectionState {
  const [selection, setSelection] = React.useState<[number, number]>([0, numBlocks]);
  const [baselineSelection, setBaselineSelection] = React.useState<[number, number] | null>(null);
  const [dragStart, setDragStart] = React.useState<number | null>(null);
  const [dragEnd, setDragEnd] = React.useState<number | null>(null);
  const [dragIsBaseline, setDragIsBaseline] = React.useState(false);

  React.useEffect(() => {
    if (isBaseRun && setBaseRunSelection) setBaseRunSelection(selection);
  }, [isBaseRun, selection, setBaseRunSelection]);

  React.useEffect(() => {
    // Keep the same tuple when nothing changes: everything derived from the selection
    // (and the flamegraph zoom) is rebuilt when its identity changes.
    const keep = (prev: [number, number], s: number, e: number): [number, number] =>
      prev[0] === s && prev[1] === e ? prev : [s, e];
    setSelection((prev) => {
      const [s, e] = prev;
      if (numBlocks === 0) return keep(prev, 0, 0);
      // Cells start bufferBlocksBefore blocks before the first block
      const alignedStart = Math.max(
        0,
        Math.floor((s + bufferBlocksBefore) / groupSize) * groupSize - bufferBlocksBefore,
      );
      const alignedEnd = Math.min(
        numBlocks,
        Math.ceil((e + bufferBlocksBefore) / groupSize) * groupSize - bufferBlocksBefore,
      );
      // Reset to full range when the previous selection has gone out of bounds
      // OR realigning has produced an empty range (e.g. switching from an empty
      // profile back to a non-empty one would otherwise leave selection at [0,0]
      // and render an empty flamegraph).
      if (alignedStart >= numBlocks || alignedEnd <= alignedStart) return keep(prev, 0, numBlocks);
      return keep(prev, alignedStart, alignedEnd);
    });
  }, [groupSize, bufferBlocksBefore, numBlocks]);

  const resetSelection = React.useCallback(() => {
    setSelection([0, numBlocks]);
    setBaselineSelection(null);
  }, [numBlocks]);

  return {
    selection,
    setSelection,
    baselineSelection,
    setBaselineSelection,
    dragStart,
    dragEnd,
    dragIsBaseline,
    setDragStart,
    setDragEnd,
    setDragIsBaseline,
    resetSelection,
  };
}

/**
 * Horizontal zoom/pan within [baseX, baseX + baseW) (the zoomed node, or the root).
 * Ctrl/cmd+wheel zooms around the cursor; shift+wheel, horizontal trackpad scroll,
 * or dragging pans. A null view shows the whole base range. The caller keeps the
 * view, since the flamegraph is built for it.
 */
export function useHorizontalZoom(
  canvasRef: React.RefObject<HTMLCanvasElement | null>,
  baseX: number,
  baseW: number,
  view: FlamegraphWindow | null,
  setView: React.Dispatch<React.SetStateAction<FlamegraphWindow | null>>,
) {
  // Clamp a window to the base range; null when it covers all of it. Zooming
  // stops once a single sample fills the width.
  const clampView = React.useCallback(
    (x: number, w: number): FlamegraphWindow | null => {
      const minW = Math.min(baseW, 1);
      const clampedW = Math.min(Math.max(w, minW), baseW);
      if (clampedW >= baseW) return null;
      return { x: Math.min(Math.max(x, baseX), baseX + baseW - clampedW), w: clampedW };
    },
    [baseX, baseW],
  );

  // Wheel and drag events can fire faster than the display refreshes, and each
  // view change redraws every node, so apply them at most once per frame.
  const pendingUpdates = React.useRef<((v: FlamegraphWindow | null) => FlamegraphWindow | null)[]>([]);
  const frame = React.useRef(0);
  const queueView = React.useCallback(
    (update: (v: FlamegraphWindow | null) => FlamegraphWindow | null) => {
      pendingUpdates.current.push(update);
      if (frame.current) return;
      frame.current = requestAnimationFrame(() => {
        frame.current = 0;
        const updates = pendingUpdates.current;
        pendingUpdates.current = [];
        setView((prev) => updates.reduce((v, f) => f(v), prev));
      });
    },
    [setView],
  );
  React.useEffect(() => () => cancelAnimationFrame(frame.current), []);

  // React's onWheel is passive, so preventDefault (to stop the page or the
  // vertical scroll box from also scrolling) needs a native listener.
  React.useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || baseW <= 0) return;
    const onWheel = (e: WheelEvent) => {
      const rect = canvas.getBoundingClientRect();
      // deltaMode is pixels (0), lines (1), or pages (2).
      let unit = 1;
      if (e.deltaMode === 1) unit = 16;
      else if (e.deltaMode === 2) unit = rect.height;

      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const frac = (e.clientX - rect.left) / rect.width;
        queueView((prev) => {
          const x = prev ? prev.x : baseX;
          const w = prev ? prev.w : baseW;
          const newW = w * Math.exp(e.deltaY * unit * 0.002);
          return clampView(x + frac * w - frac * newW, newW);
        });
        return;
      }

      let dx = 0;
      if (e.shiftKey) dx = e.deltaY || e.deltaX;
      else if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) dx = e.deltaX;
      if (dx === 0) return;
      e.preventDefault();
      queueView((prev) => (prev ? clampView(prev.x + ((dx * unit) / rect.width) * prev.w, prev.w) : null));
    };
    canvas.addEventListener("wheel", onWheel, { passive: false });
    return () => canvas.removeEventListener("wheel", onWheel);
  }, [canvasRef, baseX, baseW, clampView, queueView]);

  // Drag-to-pan while zoomed in. A drag past a few pixels should not also
  // count as a click, so the click handler checks consumeDrag() first.
  const drag = React.useRef<{ startX: number; viewX: number; moved: boolean } | null>(null);
  const onMouseDown = React.useCallback(
    (e: React.MouseEvent<HTMLCanvasElement>) => {
      // A pan released off the canvas never reaches onClick to consume its drag.
      drag.current = null;
      if (e.button !== 0 || !view) return;
      const width = e.currentTarget.getBoundingClientRect().width;
      const w = view.w;
      drag.current = { startX: e.clientX, viewX: view.x, moved: false };
      const onMove = (ev: MouseEvent) => {
        const d = drag.current;
        if (!d) return;
        const dx = ev.clientX - d.startX;
        if (Math.abs(dx) > 3) d.moved = true;
        if (d.moved) queueView(() => clampView(d.viewX - (dx / width) * w, w));
      };
      const onUp = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
      };
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    },
    [view, clampView, queueView],
  );
  const consumeDrag = React.useCallback((): boolean => {
    const moved = drag.current?.moved ?? false;
    drag.current = null;
    return moved;
  }, []);

  const resetView = React.useCallback(() => setView(null), [setView]);

  return {
    viewX: view ? view.x : baseX,
    viewW: view ? view.w : baseW,
    resetView,
    onMouseDown,
    consumeDrag,
  };
}
