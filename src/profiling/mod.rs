mod cct;
#[cfg(feature = "hotline")]
mod hotline;
pub mod jfr;
pub mod perf;
pub mod symbols;
use crate::data::common::compression::{
    base64_chunks, decode_base64_chunks, VarintReader, VarintStream,
};
use crate::data::common::data_formats::KeyValueData;
use crate::data::TimeEnum;
use crate::data_collection::InitParams;
use anyhow::{anyhow, bail, ensure, Result};
use cct::{Frames, NodeSamples};
use log::error;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};

/// How far past its start time a profile can extend, to avoid unbounded memory allocations.
const MAX_PROFILE_DURATION_MS: u64 = 24 * 60 * 60 * 1000;

/// Dynamically decide block width in ms based on profile duration. The below map is
/// (up to this #minutes, the block width in ms),
/// with every width dividing a second or minute and max width at 2 second.
const BLOCK_WIDTHS_MS: [(u64, u64); 10] = [
    (15, 20),
    (20, 50),
    (25, 100),
    (30, 200),
    (59, 500),
    (60, 1000),
    (72, 1200),
    (75, 1250),
    (90, 1500),
    (112, 1875),
];
fn block_width_ms(init_params: &InitParams) -> u64 {
    let duration_ms = match (&init_params.collection_start, &init_params.collection_end) {
        (Some(TimeEnum::DateTime(start)), Some(TimeEnum::DateTime(end))) => {
            (*end - *start).num_milliseconds().max(0) as u64
        }
        _ => init_params.period.saturating_mul(1000),
    };
    let minutes = duration_ms / 60_000;
    BLOCK_WIDTHS_MS
        .iter()
        .find(|&&(max_minutes, _)| minutes <= max_minutes)
        .map_or(2000, |&(_, width_ms)| width_ms)
}

/// Everything about a Profiler run - when it started running, the profiles it collected, metadata, etc.
/// Also provides APIs to build and access its profiles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profiler {
    /// Start time of the profiler in milliseconds since epoch
    pub start_time_ms: i64,
    /// Duration of each block in milliseconds
    pub block_width_ms: u64,
    /// Metadata (e.g., source, architecture, JVM version)
    pub metadata: KeyValueData,
    /// Profiles in storage form.
    pub packed_profiles: HashMap<String, PackedProfile>,
    /// Profiles in building form.
    #[serde(skip)]
    profile_builders: HashMap<String, ProfileBuilder>,
    /// Profiles in accessible form.
    #[serde(skip)]
    profiles: HashMap<String, Profile>,
    /// Time range [start, end] of the queries in milliseconds since epoch, or all blocks if None
    #[serde(skip)]
    time_range: Option<(i64, i64)>,
}

// Public functions for building Profiler
impl Profiler {
    pub fn new(start_time_ms: i64, init_params: &InitParams) -> Self {
        Self::new_with_block_width(start_time_ms, block_width_ms(init_params))
    }

    pub fn new_with_block_width(start_time_ms: i64, block_width_ms: u64) -> Self {
        Profiler {
            start_time_ms,
            block_width_ms,
            metadata: KeyValueData::default(),
            packed_profiles: HashMap::new(),
            profile_builders: HashMap::new(),
            profiles: HashMap::new(),
            time_range: None,
        }
    }

    /// Insert a stack with its samples as a list of (sample_time_ms, count) pairs.
    /// Returns the stack's leaf node id.
    pub fn insert_stack(
        &mut self,
        profile_type: &str,
        thread_state: ThreadState,
        frames: &[impl AsRef<str>],
        samples: &[(i64, u64)],
    ) -> u32 {
        let block_samples =
            block_samples(self.first_block_start_ms(), self.block_width_ms, samples);

        let builder = match self.profile_builders.get_mut(profile_type) {
            Some(builder) => builder,
            None => self
                .profile_builders
                .entry(profile_type.to_string())
                .or_default(),
        };

        builder.insert_stack(thread_state, frames, block_samples)
    }

    /// Insert more samples to an existing leaf node.
    pub fn add_leaf_samples(
        &mut self,
        profile_type: &str,
        thread_state: ThreadState,
        leaf_node: u32,
        samples: &[(i64, u64)],
    ) {
        let block_samples =
            block_samples(self.first_block_start_ms(), self.block_width_ms, samples);
        if let Some(builder) = self.profile_builders.get_mut(profile_type) {
            builder.add_leaf_samples(thread_state, leaf_node, block_samples);
        }
    }

    /// Builds the profiles of the inserted stacks, and packs them into `packed_profiles`.
    pub fn finish_build(&mut self) {
        for (profile_type, builder) in self.profile_builders.drain() {
            self.packed_profiles
                .insert(profile_type, PackedProfile::from(builder.build()));
        }
    }

    pub fn add_empty_profile(&mut self, profile_type: &str) {
        self.packed_profiles
            .entry(profile_type.to_string())
            .or_insert_with(|| PackedProfile::from(Profile::empty()));
    }
}

// Public functions for querying Profiler
impl Profiler {
    /// Get sample count for a stack pattern in a specific profile type.
    /// Returns 0 if the profile type doesn't exist.
    pub fn get_samples(
        &mut self,
        profile_type: &str,
        pattern: &[&str],
        frame_type: Option<FrameType>,
        thread_states: &[ThreadState],
        total_samples: bool,
    ) -> u64 {
        self.get_profile(profile_type).map_or(0, |profile| {
            profile.get_samples(pattern, frame_type, thread_states, total_samples)
        })
    }

    /// Get total samples across all nodes for a specific profile type.
    /// Returns 0 if the profile type doesn't exist.
    pub fn get_total_samples(&mut self, profile_type: &str, thread_states: &[ThreadState]) -> u64 {
        self.get_profile(profile_type)
            .map_or(0, |profile| profile.get_total_samples(thread_states))
    }

    /// Apply a time range to all profiles, which cover a range of blocks from which the number of
    /// samples is computed.
    pub fn set_time_range(&mut self, start_time_ms: i64, end_time_ms: i64) {
        if self.time_range == Some((start_time_ms, end_time_ms)) {
            return;
        }
        self.time_range = Some((start_time_ms, end_time_ms));
        if let Some(block_idx_range) = self.block_idx_range() {
            for profile in self.profiles.values_mut() {
                profile.set_block_idx_range(block_idx_range);
            }
        }
    }

    /// Start time of the first block aligned to whole multiples of the width,
    /// so that the profiles in the Profiler share block boundaries.
    fn first_block_start_ms(&self) -> i64 {
        self.start_time_ms - self.start_time_ms % self.block_width_ms as i64
    }

    /// The range of blocks [start, end) that overlap current time range.
    fn block_idx_range(&self) -> Option<(usize, usize)> {
        let (start_time_ms, end_time_ms) = self.time_range?;
        let first_block_ms = self.first_block_start_ms();
        let offset_ms = |time_ms: i64| time_ms.saturating_sub(first_block_ms).max(0) as u64;
        let start_idx = (offset_ms(start_time_ms) / self.block_width_ms) as usize;
        let end_idx = if end_time_ms >= start_time_ms && end_time_ms >= first_block_ms {
            (offset_ms(end_time_ms) / self.block_width_ms) as usize + 1
        } else {
            start_idx
        };
        Some((start_idx, end_idx))
    }

    /// Get the corresponding profile. Unpacked upon first access.
    fn get_profile(&mut self, profile_type: &str) -> Option<&Profile> {
        if !self.profiles.contains_key(profile_type) {
            let packed_profile = self.packed_profiles.get(profile_type)?;
            let mut profile = packed_profile.unpack().unwrap_or_else(|e| {
                error!("Failed to unpack the {profile_type} profile: {e}");
                Profile::empty()
            });
            if let Some(block_idx_range) = self.block_idx_range() {
                profile.set_block_idx_range(block_idx_range);
            }
            self.profiles.insert(profile_type.to_string(), profile);
        }
        self.profiles.get(profile_type)
    }
}

/// Frame name of the root of every call tree.
const ROOT_FRAME: &str = "[root]";

/// Turn each (sample_time_ms, count) sample into (block_idx, count).
fn block_samples(
    first_block_ms: i64,
    block_width_ms: u64,
    samples: &[(i64, u64)],
) -> impl Iterator<Item = (usize, u64)> + '_ {
    samples.iter().filter_map(move |&(sample_time_ms, count)| {
        let offset_ms = sample_time_ms.saturating_sub(first_block_ms).max(0) as u64;
        // This usually means the timestamps are off, so drop it to avoid unbounded memory alloc.
        (offset_ms <= MAX_PROFILE_DURATION_MS)
            .then_some(((offset_ms / block_width_ms) as usize, count))
    })
}

/// The building form of a profile, which allows easy updates of the call tree and blocks.
/// Use seeded foldhash for hashmaps for better hashing performance.
#[derive(Debug, Clone)]
pub struct ProfileBuilder {
    /// Frame name -> frame id
    frame_ids: foldhash::HashMap<String, u32>,
    /// Parent of every node, index 0 is the root
    node_parents: Vec<u32>,
    /// Frame id of every node
    node_frame_ids: Vec<u32>,
    /// (parent node id, frame id) -> child node id, for fast tree insertion
    children: foldhash::HashMap<(u32, u32), u32>,
    /// Time-ordered blocks of #sample for leaves, (thread state, leaf node id) -> sample count
    blocks: Vec<foldhash::HashMap<(ThreadState, u32), u64>>,
}

impl Default for ProfileBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl ProfileBuilder {
    pub fn new() -> Self {
        Self {
            frame_ids: foldhash::HashMap::from_iter([(ROOT_FRAME.to_string(), 0)]),
            node_parents: vec![0],
            node_frame_ids: vec![0],
            children: foldhash::HashMap::default(),
            blocks: Vec::new(),
        }
    }

    pub fn insert_stack(
        &mut self,
        thread_state: ThreadState,
        frames: &[impl AsRef<str>],
        block_samples: impl IntoIterator<Item = (usize, u64)>,
    ) -> u32 {
        let mut node_id = 0u32;
        for frame_name in frames {
            let frame_name = frame_name.as_ref();
            let frame_id = match self.frame_ids.get(frame_name) {
                Some(&frame_id) => frame_id,
                None => {
                    let frame_id = self.frame_ids.len() as u32;
                    self.frame_ids.insert(frame_name.to_string(), frame_id);
                    frame_id
                }
            };

            node_id = match self.children.entry((node_id, frame_id)) {
                Entry::Occupied(entry) => *entry.get(),
                Entry::Vacant(entry) => {
                    let new_node_id = self.node_parents.len() as u32;
                    self.node_parents.push(node_id);
                    self.node_frame_ids.push(frame_id);
                    *entry.insert(new_node_id)
                }
            };
        }

        self.add_leaf_samples(thread_state, node_id, block_samples);

        node_id
    }

    pub fn add_leaf_samples(
        &mut self,
        thread_state: ThreadState,
        node_id: u32,
        block_samples: impl IntoIterator<Item = (usize, u64)>,
    ) {
        for (block_idx, count) in block_samples {
            if self.blocks.len() <= block_idx {
                self.blocks
                    .resize_with(block_idx + 1, foldhash::HashMap::default);
            }
            *self.blocks[block_idx]
                .entry((thread_state, node_id))
                .or_default() += count;
        }
    }

    pub fn build(self) -> Profile {
        Profile::from_builder(self)
    }
}

/// The accessible form of a profile. All CC Tree nodes are in DEPTH-FIRST ORDER. This allows
/// more compact storage to reduce max RSS while keeping efficient node pattern matching.
#[derive(Debug, Clone)]
pub struct Profile {
    /// End of every node's subtree: the subtree of node v is the nodes [v, node_subtree_ends[v])
    node_subtree_ends: Vec<u32>,
    frames: Frames,
    node_samples: NodeSamples,
}

impl Profile {
    /// A profile without samples
    fn empty() -> Self {
        ProfileBuilder::new().build()
    }

    /// Returns sum of sample counts for call graph nodes matching a stack pattern.
    /// Pattern frames must appear in order walking from root to leaf (i.e., parent→child order).
    /// Example: pattern ["A", "C"] matches nodes named "C" that have an ancestor named "A".
    ///
    /// - total_samples: stops at the shallowest full match (total_samples includes descendants).
    /// - self_samples: continues to all nodes matching the last regex at any depth.
    fn get_samples(
        &self,
        pattern: &[&str],
        frame_type: Option<FrameType>,
        thread_states: &[ThreadState],
        total_samples: bool,
    ) -> u64 {
        if pattern.is_empty() {
            return 0;
        }

        // Convert patterns to regex with frame_type suffix added to last pattern.
        let regexes: Vec<Regex> = pattern
            .iter()
            .enumerate()
            .map(|(idx, frame)| {
                let suffix = if idx == pattern.len() - 1 {
                    frame_type.map_or(FrameType::any_regex_suffix(), |ft| ft.regex_suffix())
                } else {
                    FrameType::any_regex_suffix()
                };
                // Group the pattern so a top-level alternation stays anchored at both ends.
                Regex::new(&format!("^(?:{}){}$", frame, suffix)).unwrap()
            })
            .collect();

        let (first_regex, next_regexes) = regexes.split_first().unwrap();
        let mut matched_nodes = self.frames.matched_nodes(first_regex);
        for regex in next_regexes {
            matched_nodes.move_into_subtrees(&self.node_subtree_ends);
            if matched_nodes.is_empty() {
                return 0;
            }
            matched_nodes &= &self.frames.matched_nodes(regex);
        }

        if total_samples {
            self.node_samples.get_nodes_total_samples(
                thread_states,
                &matched_nodes,
                &self.node_subtree_ends,
            )
        } else {
            self.node_samples
                .get_nodes_self_samples(thread_states, &matched_nodes)
        }
    }

    /// Get total samples across all nodes for specified thread states.
    /// If thread_states is empty, sums all thread states.
    fn get_total_samples(&self, thread_states: &[ThreadState]) -> u64 {
        self.node_samples.get_total_samples(thread_states)
    }

    /// Sets the block idx range [start, end) where the sample counts of the nodes are computed.
    pub fn set_block_idx_range(&mut self, block_idx_range: (usize, usize)) {
        self.node_samples.set_block_idx_range(block_idx_range);
    }
}

// Conversions between different forms of Profile
impl Profile {
    /// Complete the build of a builder and renumber the node ids in depth-first order.
    fn from_builder(profile_builder: ProfileBuilder) -> Self {
        // Only needed during insertion
        drop(profile_builder.children);

        let mut frame_names = vec![String::new(); profile_builder.frame_ids.len()];
        for (frame_name, frame_id) in profile_builder.frame_ids {
            frame_names[frame_id as usize] = frame_name;
        }

        let num_nodes = profile_builder.node_parents.len();

        // Sort the node ids in depth-first order:
        // Number of nodes in every subtree
        let mut subtree_sizes = vec![1u32; num_nodes];
        for node_id in (1..num_nodes).rev() {
            subtree_sizes[profile_builder.node_parents[node_id] as usize] += subtree_sizes[node_id];
        }
        // The new id of the next child of every node
        let mut next_child_ids = vec![1u32; num_nodes];
        let mut new_node_ids = vec![0u32; num_nodes];
        for node_id in 1..num_nodes {
            let parent = profile_builder.node_parents[node_id] as usize;
            let new_node_id = next_child_ids[parent];
            new_node_ids[node_id] = new_node_id;
            next_child_ids[parent] += subtree_sizes[node_id];
            next_child_ids[node_id] = new_node_id + 1;
        }

        let mut dfs_node_frame_ids = vec![0u32; num_nodes];
        let mut dfs_node_subtree_ends = vec![0u32; num_nodes];
        for node_id in 0..num_nodes {
            let new_node_id = new_node_ids[node_id];
            dfs_node_frame_ids[new_node_id as usize] = profile_builder.node_frame_ids[node_id];
            dfs_node_subtree_ends[new_node_id as usize] = new_node_id + subtree_sizes[node_id];
        }

        let num_blocks = profile_builder.blocks.len();
        let profile_blocks = ProfileBlocks::from_profile_builder_blocks(
            profile_builder.blocks.into_iter().map(|block| {
                block.into_iter().map(|((thread_state, node_id), count)| {
                    (thread_state, new_node_ids[node_id as usize], count)
                })
            }),
        );

        Profile {
            frames: Frames::new(frame_names, dfs_node_frame_ids),
            node_subtree_ends: dfs_node_subtree_ends,
            node_samples: NodeSamples::new(num_nodes, num_blocks, profile_blocks),
        }
    }

    fn into_packed(self) -> PackedProfile {
        let num_blocks = self.node_samples.num_blocks();
        let blocks = self.node_samples.into_blocks();
        let thread_states = blocks
            .keys()
            .map(|thread_state| thread_state.id())
            .collect();
        let blocks_sizes = blocks
            .values()
            .map(|state_blocks| state_blocks.leaf_nodes.len())
            .collect();
        let frame_names = self.frames.frame_names();
        let mut stream = VarintStream::new();
        stream.write(frame_names.iter().map(|frame| frame.len() as u64));
        for frame in frame_names {
            stream.write_bytes(frame.as_bytes());
        }
        stream.write(self.frames.node_frame_ids().iter().copied());
        stream.write(Self::node_subtree_ends_to_depths(self.node_subtree_ends));
        for state_blocks in blocks.into_values() {
            state_blocks.delta_encode_into_varint_stream(&mut stream);
        }

        PackedProfile {
            num_frames: frame_names.len(),
            num_nodes: self.frames.node_frame_ids().len(),
            num_blocks,
            thread_states,
            blocks_sizes,
            data: base64_chunks(&stream.finish()),
        }
    }

    fn from_packed(packed_profile: &PackedProfile) -> Result<Self> {
        let num_nodes = packed_profile.num_nodes;
        ensure!(num_nodes > 0, "the profile contains no data");

        let zlib_stream = decode_base64_chunks(&packed_profile.data)?;
        let mut stream = VarintReader::new(&zlib_stream);

        let frame_lengths: Vec<usize> = stream.read(packed_profile.num_frames)?;
        let frame_names = frame_lengths
            .into_iter()
            .map(|length| stream.read_string(length))
            .collect::<Result<Vec<String>, _>>()?;

        let node_frame_ids: Vec<u32> = stream.read(num_nodes)?;
        if let Some(frame_id) = node_frame_ids
            .iter()
            .find(|&&frame_id| frame_id as usize >= frame_names.len())
        {
            bail!("frame id {frame_id} out of range");
        }

        let node_subtree_ends = Self::node_depths_to_subtree_ends(stream.read(num_nodes)?)?;

        ensure!(
            packed_profile.thread_states.len() == packed_profile.blocks_sizes.len(),
            "{} thread states but {} blocks sizes",
            packed_profile.thread_states.len(),
            packed_profile.blocks_sizes.len()
        );
        let mut blocks = BTreeMap::new();

        for (&thread_state_id, &blocks_size) in packed_profile
            .thread_states
            .iter()
            .zip(&packed_profile.blocks_sizes)
        {
            let thread_state = ThreadState::from_id(thread_state_id)
                .ok_or_else(|| anyhow!("unknown thread state {thread_state_id}"))?;

            let block_offset_deltas: Vec<usize> = stream.read(packed_profile.num_blocks)?;
            let leaf_node_deltas: Vec<u32> = stream.read(blocks_size)?;
            let num_samples: Vec<u64> = stream.read(blocks_size)?;

            let cur_thread_state_blocks = ProfileBlocks::from_delta_decoded(
                block_offset_deltas,
                leaf_node_deltas,
                num_samples,
                num_nodes,
            )
            .map_err(|error| anyhow!("{error} in the blocks of thread state {thread_state_id}"))?;

            ensure!(
                blocks
                    .insert(thread_state, cur_thread_state_blocks)
                    .is_none(),
                "thread state {thread_state_id} appears more than once"
            );
        }

        Ok(Profile {
            frames: Frames::new(frame_names, node_frame_ids),
            node_subtree_ends,
            node_samples: NodeSamples::new(num_nodes, packed_profile.num_blocks, blocks),
        })
    }

    /// Convert an array of a node's subtree end to a node's depth. A subtree end is up to
    /// O(# distinct call paths), while a depth is up to O(length of deepest stack), which is
    /// significantly smaller and benefits varint during storage.
    ///
    /// Requirements:
    /// - The root has depth 0, and its subtree ends at the number of nodes.
    /// - the node ids are in depth-first order. This way, the subtree of a node is the nodes
    ///   [node, subtree end), and it ends at the next node that is not deeper than the node.
    fn node_subtree_ends_to_depths(node_subtree_ends: Vec<u32>) -> Vec<u32> {
        let mut node_depths = node_subtree_ends;
        // Subtree ends of the ancestors of the current node
        let mut ancestor_subtree_ends: Vec<u32> = Vec::new();
        for (node_id, node_depth) in node_depths.iter_mut().enumerate() {
            while ancestor_subtree_ends
                .last()
                .is_some_and(|&subtree_end| subtree_end as usize <= node_id)
            {
                ancestor_subtree_ends.pop();
            }
            let subtree_end = *node_depth;
            *node_depth = ancestor_subtree_ends.len() as u32;
            ancestor_subtree_ends.push(subtree_end);
        }
        node_depths
    }

    /// Convert an array of a node's depth to a node's subtree end. See above.
    fn node_depths_to_subtree_ends(node_depths: Vec<u32>) -> Result<Vec<u32>> {
        let num_nodes = node_depths.len() as u32;
        let mut node_subtree_ends = node_depths;
        let mut last_node_at_depth: Vec<u32> = Vec::new();
        for node_id in 0..node_subtree_ends.len() {
            let depth = node_subtree_ends[node_id] as usize;

            let is_valid_depth = if node_id == 0 {
                depth == 0
            } else {
                depth >= 1 && depth <= last_node_at_depth.len()
            };
            ensure!(is_valid_depth, "invalid depth {depth} of node {node_id}");

            for last_node in last_node_at_depth.drain(depth..) {
                node_subtree_ends[last_node as usize] = node_id as u32;
            }
            last_node_at_depth.push(node_id as u32);
        }
        for last_node in last_node_at_depth {
            node_subtree_ends[last_node as usize] = num_nodes;
        }

        Ok(node_subtree_ends)
    }
}

/// It is the only source of truth for number of samples in each time block for a thread state,
/// stored using the CSR layout.
///
/// An i within [block_offsets[b], block_offsets[b + 1]) means leaf_nodes[i] has num_samples[i] in
/// time block b. Node ids within each block are sorted to allow unsigned delta encoding.
#[derive(Debug, Clone, PartialEq)]
struct ProfileBlocks {
    block_offsets: Vec<usize>,
    leaf_nodes: Vec<u32>,
    num_samples: Vec<u64>,
}

impl ProfileBlocks {
    /// Build from the blocks in ProfileBuilder, which has the format of:
    /// an iterator of blocks, where each block is an iterator of (thread state, node id, the node's #samples).
    fn from_profile_builder_blocks(
        builder_blocks: impl Iterator<Item = impl Iterator<Item = (ThreadState, u32, u64)>>,
    ) -> BTreeMap<ThreadState, Self> {
        let mut profile_blocks: BTreeMap<ThreadState, ProfileBlocks> = BTreeMap::new();

        // Define the vec once and refill it for every block to reuse allocations.
        let mut cur_block_samples: Vec<(ThreadState, u32, u64)> = Vec::new();
        for (block_idx, builder_block) in builder_blocks.enumerate() {
            cur_block_samples.clear();
            cur_block_samples.extend(builder_block);
            cur_block_samples.sort_unstable();

            for &(thread_state, node_id, count) in &cur_block_samples {
                let thread_state_profile_blocks = profile_blocks
                    .entry(thread_state)
                    .or_insert_with(|| ProfileBlocks {
                        block_offsets: vec![0; block_idx + 1],
                        leaf_nodes: Vec::new(),
                        num_samples: Vec::new(),
                    });
                thread_state_profile_blocks.leaf_nodes.push(node_id);
                thread_state_profile_blocks.num_samples.push(count);
            }

            for state_blocks in profile_blocks.values_mut() {
                state_blocks
                    .block_offsets
                    .push(state_blocks.leaf_nodes.len());
            }
        }

        profile_blocks
    }

    /// Perform delta encoding for block offsets and leaf node ids:
    /// Turning [a, b, c, d, ...] to [a, b-a, c-b, d-c, ...]
    /// This gives smaller values that benefit varint and lower variance that benefits compression.
    /// All data are written into a varint stream after encoding.
    fn delta_encode_into_varint_stream(self, varint_stream: &mut VarintStream) {
        let mut leaf_nodes_delta = self.leaf_nodes;
        let mut block_offset_deltas: Vec<u32> = Vec::new();

        for block in self.block_offsets.windows(2) {
            block_offset_deltas.push((block[1] - block[0]) as u32);
            let mut prev_node_id = 0;
            for leaf_node_delta in &mut leaf_nodes_delta[block[0]..block[1]] {
                let cur_node_id = *leaf_node_delta;
                *leaf_node_delta = cur_node_id - prev_node_id;
                prev_node_id = cur_node_id;
            }
        }

        varint_stream.write(block_offset_deltas);
        varint_stream.write(leaf_nodes_delta);
        varint_stream.write(self.num_samples);
    }

    /// Rebuild from delta-encoded arrays.
    fn from_delta_decoded(
        block_offset_deltas: Vec<usize>,
        leaf_nodes_deltas: Vec<u32>,
        num_samples: Vec<u64>,
        num_nodes: usize,
    ) -> Result<Self> {
        let mut block_offsets = Vec::with_capacity(block_offset_deltas.len() + 1);
        block_offsets.push(0);
        let mut cur_block_offset: usize = 0;
        for block_offset_delta in block_offset_deltas {
            cur_block_offset = cur_block_offset.saturating_add(block_offset_delta);
            block_offsets.push(cur_block_offset);
        }

        ensure!(
            cur_block_offset == leaf_nodes_deltas.len(),
            "invalid block offset deltas"
        );

        let mut leaf_nodes = Vec::with_capacity(leaf_nodes_deltas.len());
        for block in block_offsets.windows(2) {
            let mut leaf_node_id: u32 = 0;
            for leaf_nodes_delta in &leaf_nodes_deltas[block[0]..block[1]] {
                leaf_node_id = leaf_node_id.saturating_add(*leaf_nodes_delta);
                ensure!(
                    (leaf_node_id as usize) < num_nodes,
                    "node id {leaf_node_id} is not less than number of nodes {num_nodes}"
                );
                leaf_nodes.push(leaf_node_id);
            }
        }

        Ok(ProfileBlocks {
            block_offsets,
            leaf_nodes,
            num_samples,
        })
    }
}

/// The storage format of Profile with reduced size. The core is the data field, which is the base64
/// chunks of a zlib stream of LEB128 varints in the below format:
///
/// |__ frame lengths __|____ frame names ____|__ node_frame_ids __|__ node_depths __|__ blocks ...
/// |---- num_frames ---|- each frame length -|----- num_nodes ----|--- num_nodes ---|
///
/// A blocks for thread_states[i] has the below format:
/// |__ block_offset_deltas __|__ leaf_node_deltas __|____ num_samples ____|
/// |------- num_blocks ------|--- blocks_sizes[i] --|-- blocks_sizes[i] --|
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackedProfile {
    num_frames: usize,
    num_nodes: usize,
    num_blocks: usize,
    thread_states: Vec<u8>,
    blocks_sizes: Vec<usize>,
    data: Vec<String>,
}

impl From<Profile> for PackedProfile {
    fn from(profile: Profile) -> Self {
        profile.into_packed()
    }
}

impl PackedProfile {
    pub fn unpack(&self) -> Result<Profile> {
        Profile::from_packed(self)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub enum FrameType {
    Jit,         // _[j]
    Inlined,     // _[i]
    Kernel,      // _[k]
    Interpreted, // _[0]
    C1,          // _[1]
    Vdso,        // _[v]
    Cpp,         // _[c], a native frame whose symbol async-profiler demangled (C++ or Rust)
    #[default]
    Native, // no suffix
}

impl FrameType {
    pub(crate) fn literal_suffix(&self) -> &'static str {
        match self {
            FrameType::Jit => "_[j]",
            FrameType::Inlined => "_[i]",
            FrameType::Kernel => "_[k]",
            FrameType::Interpreted => "_[0]",
            FrameType::C1 => "_[1]",
            FrameType::Vdso => "_[v]",
            FrameType::Cpp => "_[c]",
            FrameType::Native => "",
        }
    }

    pub(crate) fn regex_suffix(&self) -> &'static str {
        match self {
            FrameType::Jit => "_\\[j\\]",
            FrameType::Inlined => "_\\[i\\]",
            FrameType::Kernel => "_\\[k\\]",
            FrameType::Interpreted => "_\\[0\\]",
            FrameType::C1 => "_\\[1\\]",
            FrameType::Vdso => "_\\[v\\]",
            FrameType::Cpp => "_\\[c\\]",
            FrameType::Native => "",
        }
    }

    /// Regex pattern that matches any frame type suffix (including none).
    pub(crate) fn any_regex_suffix() -> &'static str {
        "(_\\[(0|j|i|k|1|v|c)\\])?"
    }

    pub(crate) fn from_jfr_name(name: &str) -> Self {
        match name {
            "Interpreted" => FrameType::Interpreted,
            "JIT compiled" => FrameType::Jit,
            "Inlined" => FrameType::Inlined,
            "Kernel" => FrameType::Kernel,
            "C1 compiled" => FrameType::C1,
            "C++" => FrameType::Cpp,
            _ => FrameType::Native,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ThreadState {
    None = 0,
    AsyncRunnable = 1,
    AsyncSleeping = 2,
    AsyncDefault = 3,
}

impl ThreadState {
    pub const ALL: [ThreadState; 3] = [
        ThreadState::AsyncRunnable,
        ThreadState::AsyncSleeping,
        ThreadState::AsyncDefault,
    ];

    pub fn from_jfr_name(name: &str) -> Self {
        match name {
            "STATE_RUNNABLE" => ThreadState::AsyncRunnable,
            "STATE_SLEEPING" => ThreadState::AsyncSleeping,
            "STATE_DEFAULT" => ThreadState::AsyncDefault,
            _ => ThreadState::None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }

    /// The thread state of an id, see [`ThreadState::id`].
    fn from_id(id: u8) -> Option<Self> {
        match id {
            0 => Some(ThreadState::None),
            1 => Some(ThreadState::AsyncRunnable),
            2 => Some(ThreadState::AsyncSleeping),
            3 => Some(ThreadState::AsyncDefault),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::io::Read;

    const RUNNABLE: ThreadState = ThreadState::AsyncRunnable;
    const SLEEPING: ThreadState = ThreadState::AsyncSleeping;
    const DEFAULT: ThreadState = ThreadState::AsyncDefault;

    /// A stack sample: (sample time in ms, thread state, frames from root to leaf, count)
    type Sample = (i64, ThreadState, &'static [&'static str], u64);

    /// Builds a profile of 1 s blocks from 0 ms.
    fn build_profile(samples: &[Sample]) -> Profile {
        let mut builder = ProfileBuilder::new();
        for &(sample_time_ms, thread_state, frames, count) in samples {
            let frames: Vec<String> = frames.iter().map(|frame| frame.to_string()).collect();
            let block_idx = (sample_time_ms / 1000) as usize;
            builder.insert_stack(thread_state, &frames, [(block_idx, count)]);
        }
        builder.build()
    }

    /// (stack path, thread state) -> (self samples, total samples) of every node with samples, as
    /// `get_samples` counts them within the block idx range. In the trees of these tests, the frames
    /// of the path of a node match that node only, so they are its pattern.
    fn node_sample_counts(
        profile: &Profile,
        samples: &[Sample],
    ) -> HashMap<(String, ThreadState), (u64, u64)> {
        // The nodes are the stacks of the samples and their prefixes
        let paths: BTreeSet<&[&str]> = samples
            .iter()
            .flat_map(|&(_, _, frames, _)| (1..=frames.len()).map(move |depth| &frames[..depth]))
            .collect();
        let mut sample_counts = HashMap::new();
        for path in paths {
            for thread_state in [ThreadState::None, RUNNABLE, SLEEPING, DEFAULT] {
                let total_samples = profile.get_samples(path, None, &[thread_state], true);
                if total_samples > 0 {
                    let self_samples = profile.get_samples(path, None, &[thread_state], false);
                    sample_counts.insert(
                        (format!(";{}", path.join(";")), thread_state),
                        (self_samples, total_samples),
                    );
                }
            }
        }
        sample_counts
    }

    /// The expected sample counts of `node_sample_counts`, from the samples within the blocks
    /// [start_idx, end_idx) of 1 s each.
    fn expected_sample_counts(
        samples: &[Sample],
        start_idx: usize,
        end_idx: usize,
    ) -> HashMap<(String, ThreadState), (u64, u64)> {
        let mut sample_counts: HashMap<(String, ThreadState), (u64, u64)> = HashMap::new();
        for &(sample_time_ms, thread_state, frames, count) in samples {
            let block_idx = (sample_time_ms / 1000) as usize;
            if block_idx < start_idx || block_idx >= end_idx {
                continue;
            }
            for depth in 1..=frames.len() {
                let path = format!(";{}", frames[..depth].join(";"));
                let counts = sample_counts.entry((path, thread_state)).or_default();
                counts.1 += count;
                if depth == frames.len() {
                    counts.0 += count;
                }
            }
        }
        sample_counts
    }

    const SAMPLES: &[Sample] = &[
        (0, DEFAULT, &["main", "run", "parse", "read"], 1),
        (100, DEFAULT, &["main", "run", "parse"], 2),
        (900, RUNNABLE, &["main", "run", "compute", "add"], 3),
        (1100, DEFAULT, &["main", "gc"], 1),
        (1500, SLEEPING, &["worker", "run", "compute", "add"], 4),
        (2200, DEFAULT, &["worker", "idle"], 2),
        (2300, DEFAULT, &["main", "run", "parse", "read"], 5),
        (3999, RUNNABLE, &["main", "run", "parse"], 1),
        (4000, DEFAULT, &["worker", "run", "compute", "add"], 6),
    ];

    /// The next LEB128 varint of a stream, decoded without `VarintReader`.
    fn next_varint(stream: &[u8], pos: &mut usize) -> u64 {
        let (mut value, mut shift) = (0, 0);
        loop {
            let byte = stream[*pos];
            *pos += 1;
            value |= u64::from(byte & 0x7f) << shift;
            shift += 7;
            if byte < 0x80 {
                return value;
            }
        }
    }

    /// The frame names and the varints of the stream of a packed profile, decoded without
    /// `VarintReader`.
    fn decode_stream(packed: &PackedProfile) -> (Vec<String>, Vec<u64>) {
        let mut stream = Vec::new();
        flate2::read::ZlibDecoder::new(&decode_base64_chunks(&packed.data).unwrap()[..])
            .read_to_end(&mut stream)
            .unwrap();
        let mut pos = 0;
        let frame_lengths: Vec<u64> = (0..packed.num_frames)
            .map(|_| next_varint(&stream, &mut pos))
            .collect();
        let frames = frame_lengths
            .iter()
            .map(|&length| {
                let frame = String::from_utf8(stream[pos..pos + length as usize].to_vec());
                pos += length as usize;
                frame.unwrap()
            })
            .collect();
        let mut values = Vec::new();
        while pos < stream.len() {
            values.push(next_varint(&stream, &mut pos));
        }
        (frames, values)
    }

    /// The packed data of a stream of frame names and then `values`.
    fn pack_stream(frames: &[&[u8]], values: &[u64]) -> Vec<String> {
        let mut stream = VarintStream::new();
        stream.write(frames.iter().map(|frame| frame.len() as u64));
        for frame in frames {
            stream.write_bytes(frame);
        }
        stream.write(values.iter().copied());
        base64_chunks(&stream.finish())
    }

    #[test]
    fn samples_too_far_past_the_start_are_dropped() {
        let frames = ["main", "work"].map(String::from);
        let start_time_ms = 1_790_000_000_000;
        let past_ms = start_time_ms + MAX_PROFILE_DURATION_MS as i64 + 1;
        let kept_num_blocks = 1_000 / 20 + 1;
        // (start time, samples, samples kept, number of blocks): only the first sample is kept. A
        // wrong start time of 0 puts an epoch timestamp decades past the start.
        let cases = [
            (
                start_time_ms,
                vec![(start_time_ms + 1_000, 1), (past_ms, 2)],
                1,
                kept_num_blocks,
            ),
            (0, vec![(start_time_ms, 4)], 0, 0),
            (i64::MIN, vec![(i64::MAX, 8)], 0, 0),
        ];
        for (start_time_ms, samples, samples_kept, num_blocks) in cases {
            let mut profiler = Profiler::new_with_block_width(start_time_ms, 20);
            profiler.insert_stack("cpu", ThreadState::None, &frames, &samples);
            let profile = profiler.profile_builders.remove("cpu").unwrap().build();
            let kept = profile.get_samples(&["main", "work"], None, &[ThreadState::None], false);
            assert_eq!(kept, samples_kept);
            assert_eq!(profile.node_samples.num_blocks(), num_blocks);
        }
    }

    #[test]
    fn test_block_width_grows_with_the_collection_duration() {
        let mut init_params = InitParams::default();
        for (period, width_ms) in [
            (0, 20),
            (15 * 60 + 59, 20),
            (16 * 60, 50),
            (59 * 60, 500),
            (60 * 60, 1000),
            (61 * 60, 1200),
            (112 * 60, 1875),
            (113 * 60, 2000),
            (24 * 60 * 60, 2000),
        ] {
            init_params.period = period;
            assert_eq!(block_width_ms(&init_params), width_ms, "{period} s");
        }
        // Widths grow, and divide a second below an hour or a minute after
        for rows in BLOCK_WIDTHS_MS.windows(2) {
            assert!(rows[0].0 < rows[1].0 && rows[0].1 < rows[1].1);
        }
        for &(max_minutes, width_ms) in &BLOCK_WIDTHS_MS {
            if max_minutes < 60 {
                assert!(width_ms < 1000 && 1000u64.is_multiple_of(width_ms));
            } else {
                assert!(60_000u64.is_multiple_of(width_ms));
            }
        }
    }

    #[test]
    fn test_block_width_follows_the_collection_duration_else_the_period() {
        let start = chrono::DateTime::from_timestamp_millis(1_790_000_000_000).unwrap();
        let mut init_params = InitParams {
            period: 3600,
            collection_start: Some(TimeEnum::DateTime(start)),
            ..Default::default()
        };
        let mut ran_for = |duration: chrono::Duration| {
            init_params.collection_end = Some(TimeEnum::DateTime(start + duration));
            block_width_ms(&init_params)
        };
        // Running past the period by less than a minute, and by a minute
        assert_eq!(ran_for(chrono::Duration::seconds(3659)), 1000);
        assert_eq!(ran_for(chrono::Duration::minutes(61)), 1200);
        // Stopped early
        assert_eq!(ran_for(chrono::Duration::minutes(30)), 200);
        init_params.collection_end = None;
        assert_eq!(block_width_ms(&init_params), 1000);
    }

    #[test]
    fn test_profiler_unpacks_profiles_within_the_time_range() {
        // The profile starts 700 ms into its first block of 1 s
        let first_block_ms = 1_790_000_000_000;
        let start_time_ms = first_block_ms + 700;
        let frames = ["main"].map(String::from);
        let mut profiler = Profiler::new_with_block_width(start_time_ms, 1000);
        // Blocks 0, 1, 4, 5 and 9
        for (offset_ms, count) in [
            (800, 1),
            (1_200, 10),
            (4_400, 100),
            (5_100, 1_000),
            (9_800, 10_000),
        ] {
            for profile_type in ["cpu", "wall"] {
                let sample_time_ms = first_block_ms + offset_ms;
                profiler.insert_stack(profile_type, RUNNABLE, &frames, &[(sample_time_ms, count)]);
            }
        }
        profiler.finish_build();
        let json = serde_json::to_string(&profiler).unwrap();
        let mut profiler: Profiler = serde_json::from_str(&json).unwrap();
        assert!(profiler.profiles.is_empty());

        // Blocks 5 to 9, counted from the first block rather than from the start time. A range
        // applies to the profiles unpacked later, and only the queried profile is unpacked.
        profiler.set_time_range(first_block_ms + 5_000, first_block_ms + 9_999);
        assert_eq!(profiler.get_total_samples("cpu", &[RUNNABLE]), 11_000);
        assert_eq!(profiler.profiles.keys().collect::<Vec<_>>(), ["cpu"]);
        // The block of the end time is included. A range applies to the profiles already unpacked.
        profiler.set_time_range(start_time_ms, first_block_ms + 9_900);
        assert_eq!(profiler.get_total_samples("cpu", &[RUNNABLE]), 11_111);
        assert_eq!(profiler.get_total_samples("alloc", &[RUNNABLE]), 0);
        // An inverted range within a block, or one that ends before the first block, has no
        // blocks, and a range of one ms has its block
        profiler.set_time_range(first_block_ms + 9_900, first_block_ms + 9_850);
        assert_eq!(profiler.get_total_samples("cpu", &[RUNNABLE]), 0);
        profiler.set_time_range(first_block_ms - 1_000, first_block_ms - 1);
        assert_eq!(profiler.get_total_samples("cpu", &[RUNNABLE]), 0);
        profiler.set_time_range(first_block_ms + 9_850, first_block_ms + 9_850);
        assert_eq!(profiler.get_total_samples("cpu", &[RUNNABLE]), 10_000);

        // A profile that cannot be unpacked has no samples
        let wall = profiler.packed_profiles.get_mut("wall").unwrap();
        wall.data.clear();
        assert_eq!(profiler.get_total_samples("wall", &[RUNNABLE]), 0);

        // Only the packed profiles are serialized
        let json = serde_json::to_value(&profiler).unwrap();
        let mut fields: Vec<&String> = json.as_object().unwrap().keys().collect();
        fields.sort();
        assert_eq!(
            fields,
            [
                "block_width_ms",
                "metadata",
                "packed_profiles",
                "start_time_ms"
            ]
        );
        assert_eq!(json["packed_profiles"]["cpu"]["num_blocks"], 10);
    }

    #[test]
    fn test_packed_profile_layout() {
        let profile = build_profile(&[
            (100, RUNNABLE, &["main", "parse", "read"], 1),
            (150, RUNNABLE, &["main", "parse", "read"], 1),
            (200, RUNNABLE, &["main", "parse"], 2),
            (1400, RUNNABLE, &["main", "parse", "read"], 3),
            (1700, SLEEPING, &["main", "load", "read"], 300),
            (2600, RUNNABLE, &["main", "parse", "decode"], 2),
        ]);
        // [root], main, parse, read, decode, load, read in depth-first order
        assert_eq!(profile.node_subtree_ends, [7, 7, 5, 4, 5, 7, 7]);
        let packed = PackedProfile::from(profile);

        let (frames, values) = decode_stream(&packed);
        assert_eq!(
            frames,
            ["[root]", "main", "parse", "read", "load", "decode"]
        );
        assert_eq!(
            (packed.num_frames, packed.num_nodes, packed.num_blocks),
            (6, 7, 3)
        );
        assert_eq!(packed.thread_states, [1, 2]);
        assert_eq!(packed.blocks_sizes, [4, 1]);
        #[rustfmt::skip]
        let expected = [
            // Frame ids and depths of the nodes. decode was inserted last, and is renumbered in
            // depth-first order: [root], main, parse, read, decode, load, read
            0, 1, 2, 3, 5, 4, 3,
            0, 1, 2, 3, 3, 2, 3,
            // Runnable block offset deltas, leaf nodes as deltas, and counts: parse 2 and read 1 + 1
            // in block 0, read 3 in block 1, and decode 2 in block 2
            2, 1, 1,
            2, 1, 3, 4,
            2, 2, 3, 2,
            // Sleeping, which first appears in block 1: read under load 300
            0, 1, 0,
            6,
            300,
        ];
        assert_eq!(values, expected);
    }

    #[test]
    fn test_sample_counts_within_block_idx_range() {
        let mut profile = build_profile(SAMPLES);
        assert_eq!(profile.node_samples.num_blocks(), 5);
        assert_eq!(
            node_sample_counts(&profile, SAMPLES),
            expected_sample_counts(SAMPLES, 0, 5)
        );

        for (start_idx, end_idx) in [(1, 3), (2, 2), (3, 100), (0, 1), (6, 8)] {
            profile.set_block_idx_range((start_idx, end_idx));
            assert_eq!(
                node_sample_counts(&profile, SAMPLES),
                expected_sample_counts(SAMPLES, start_idx, end_idx),
                "block idx range [{start_idx}, {end_idx})"
            );
        }
    }

    #[test]
    fn test_get_total_samples() {
        let mut profile = build_profile(SAMPLES);
        assert_eq!(profile.get_total_samples(&[]), 25);
        assert_eq!(profile.get_total_samples(&[DEFAULT]), 17);
        assert_eq!(profile.get_total_samples(&[RUNNABLE, SLEEPING]), 8);
        assert_eq!(profile.get_total_samples(&[ThreadState::None]), 0);

        // Blocks 1 and 2
        profile.set_block_idx_range((1, 3));
        assert_eq!(profile.get_total_samples(&[]), 12);
        assert_eq!(profile.get_total_samples(&[DEFAULT]), 8);
    }

    #[test]
    fn test_get_samples() {
        let mut profile = build_profile(&[
            (0, DEFAULT, &["main", "a", "b"], 2),
            (1500, DEFAULT, &["main", "a"], 1),
            (2500, RUNNABLE, &["main", "c", "a"], 4),
            (500, DEFAULT, &["worker", "a_[j]"], 5),
            (600, DEFAULT, &["main", "a", "x", "a"], 7),
            (
                0,
                RUNNABLE,
                &["java.lang.Thread.run_[j]", "ComplexApp.main_[0]"],
                3,
            ),
            (
                0,
                RUNNABLE,
                &[
                    "java.lang.Object.wait_[j]",
                    "JVM_MonitorWait",
                    "os::PlatformEvent::park_[c]",
                ],
                2,
            ),
        ]);
        let (jit, native, cpp) = (
            Some(FrameType::Jit),
            Some(FrameType::Native),
            Some(FrameType::Cpp),
        );
        let interpreted = Some(FrameType::Interpreted);
        /// (pattern, frame type, thread states, total samples, expected samples)
        type Case = (
            &'static [&'static str],
            Option<FrameType>,
            &'static [ThreadState],
            bool,
            u64,
        );
        let cases: &[Case] = &[
            // The total samples stop at the shallowest match, and the self samples include the
            // deeper matches
            (&["a"], None, &[], true, 10 + 4 + 5),
            (&["a"], None, &[], false, 1 + 7 + 4 + 5),
            // x starts where the subtree of b ends, so it is counted too
            (&["b|x"], None, &[], true, 2 + 7),
            (&["main", "a"], None, &[], true, 10 + 4),
            (&["main", "b"], None, &[], false, 2),
            (&["main", "x", "a"], None, &[], true, 7),
            (&["a", "a"], None, &[], false, 7),
            (&["worker"], None, &[], false, 0),
            // The root matches no regex
            (&[".*", "worker"], None, &[], true, 0),
            // worker comes right after the subtree of main, so it is not under main
            (&["main", "worker", "a"], None, &[], true, 0),
            (&["nothing"], None, &[], true, 0),
            (&[], None, &[], true, 0),
            // The frame type applies to the last frame of the pattern
            (&["a"], jit, &[], true, 5),
            (&["a"], native, &[], true, 10 + 4),
            // Regex patterns
            (&["(b|c)"], None, &[], true, 2 + 4),
            (&[r"\w+", "a"], None, &[], true, 10 + 4 + 5),
            // Thread states
            (&["a"], None, &[DEFAULT], true, 10 + 5),
            (&["a"], None, &[RUNNABLE], true, 4),
            (&["a"], None, &[SLEEPING], true, 0),
            // A pattern is anchored at both ends, so a prefix of a method name doesn't match, and a
            // top-level alternation is anchored as a whole
            (&[r"ComplexApp\.main"], None, &[], true, 3),
            (&[r"ComplexApp\.main"], interpreted, &[], true, 3),
            (&[r"ComplexApp\.ma"], None, &[], true, 0),
            (&[r"y|ComplexApp\.ma"], None, &[], true, 0),
            (&[r"y|ComplexApp\.main"], None, &[], true, 3),
            // C++ frames have their own type, and an extern "C" entry point inside the JVM stays
            // native
            (&["os::PlatformEvent::park"], cpp, &[], true, 2),
            (&["os::PlatformEvent::park"], None, &[], true, 2),
            (&["os::PlatformEvent::park"], native, &[], true, 0),
            (&["JVM_MonitorWait"], native, &[], true, 2),
        ];
        for &(pattern, frame_type, thread_states, total_samples, expected) in cases {
            assert_eq!(
                profile.get_samples(pattern, frame_type, thread_states, total_samples),
                expected,
                "{pattern:?} {frame_type:?} {thread_states:?} total_samples={total_samples}"
            );
        }
        assert_eq!(FrameType::from_jfr_name("C++").literal_suffix(), "_[c]");
        assert_eq!(FrameType::from_jfr_name("Native").literal_suffix(), "");

        // Block 0 only
        profile.set_block_idx_range((0, 1));
        assert_eq!(profile.get_samples(&["a"], None, &[], true), 9 + 5);
        assert_eq!(profile.get_samples(&["main", "c"], None, &[], true), 0);

        // 100 nested frames, so a set of the nodes takes two words
        let profile = build_profile(&[(0, DEFAULT, &["a"; 100], 1)]);
        assert_eq!(profile.get_samples(&["a"], None, &[], false), 1);
    }

    #[test]
    fn test_pack_round_trip() {
        // Counts of several varint bytes, also past 32 bits, and block 5 without samples
        let more_samples: &[Sample] = &[
            (2500, RUNNABLE, &["main", "run"], 300),
            (6500, SLEEPING, &["worker", "idle"], 5_000_000_000),
        ];
        let samples = [SAMPLES, more_samples].concat();
        // Through JSON, as in the run data and the report
        let json = serde_json::to_string(&PackedProfile::from(build_profile(&samples))).unwrap();
        let unpacked = serde_json::from_str::<PackedProfile>(&json)
            .unwrap()
            .unpack()
            .unwrap();

        assert_eq!(unpacked.node_samples.num_blocks(), 7);
        assert_eq!(
            node_sample_counts(&unpacked, &samples),
            expected_sample_counts(&samples, 0, 7)
        );
        // Packed again, it is the same, so every array was unpacked as it was
        let repacked = serde_json::to_string(&PackedProfile::from(unpacked)).unwrap();
        assert_eq!(repacked, json);

        // A profile without samples
        let empty = PackedProfile::from(Profile::empty()).unpack().unwrap();
        assert_eq!(empty.node_samples.num_blocks(), 0);
        assert_eq!(empty.get_total_samples(&[]), 0);
    }

    #[test]
    fn test_unpack_rejects_invalid_profiles() {
        let valid = PackedProfile::from(build_profile(SAMPLES));
        assert!(valid.unpack().is_ok());
        // 13 nodes, 5 blocks, and the thread states 1, 2 and 3 with blocks sizes 2, 1 and 6
        assert_eq!(valid.num_nodes, 13);
        assert_eq!(valid.blocks_sizes, [2, 1, 6]);
        let assert_invalid = |change: &dyn Fn(&mut PackedProfile)| {
            let mut invalid = valid.clone();
            change(&mut invalid);
            assert!(invalid.unpack().is_err(), "{invalid:?}");
        };

        assert_invalid(&|packed| packed.num_nodes = 0);
        assert_invalid(&|packed| packed.num_nodes = 14);
        assert_invalid(&|packed| packed.num_blocks = 6);
        assert_invalid(&|packed| packed.thread_states = vec![1, 2]);
        assert_invalid(&|packed| packed.thread_states = vec![1, 1, 3]);
        assert_invalid(&|packed| packed.thread_states = vec![1, 2, 9]);
        assert_invalid(&|packed| packed.data.clear());
        assert_invalid(&|packed| packed.data = vec!["not base64".to_string()]);

        let (frames, values) = decode_stream(&valid);
        let frames: Vec<&[u8]> = frames.iter().map(|frame| frame.as_bytes()).collect();
        assert_invalid(&|packed| packed.data = pack_stream(&frames, &values[..values.len() - 1]));
        // A frame name that is not UTF-8
        let mut invalid_frames = frames.clone();
        invalid_frames[1] = &[0xff];
        assert_invalid(&|packed| packed.data = pack_stream(&invalid_frames, &values));
        // The frame ids, depths, and then the block offset deltas, leaf nodes and counts of thread
        // state 1
        let (depths, block_offset_deltas, leaf_nodes) = (13, 26, 31);
        for (idx, invalid_value) in [
            (1, 100),
            (1, 1 << 32),
            (depths, 1),
            (depths + 1, 2),
            // The last node, so that only its own depth is invalid
            (depths + 12, 0),
            (leaf_nodes, 1000),
            (block_offset_deltas, 3),
        ] {
            let mut invalid_values = values.clone();
            invalid_values[idx] = invalid_value;
            assert_invalid(&|packed| packed.data = pack_stream(&frames, &invalid_values));
        }
    }

    #[test]
    fn test_insert_stack_matches_insert_per_sample() {
        let frames = ["java.lang.Thread.run_[j]", "java.lang.Object.wait_[j]"].map(String::from);
        let block_samples = [(0, 2), (1, 3), (3, 1)];

        let mut batched = ProfileBuilder::new();
        batched.insert_stack(SLEEPING, &frames, block_samples);
        let mut per_sample = ProfileBuilder::new();
        for block_sample in block_samples {
            per_sample.insert_stack(SLEEPING, &frames, [block_sample]);
        }
        let (batched, per_sample) = (batched.build(), per_sample.build());
        assert_eq!(
            batched.frames.node_frame_ids(),
            per_sample.frames.node_frame_ids()
        );
        assert_eq!(batched.node_subtree_ends, per_sample.node_subtree_ends);
        // The leaf (node 2) holds all 6 samples, split across their blocks.
        assert_eq!(batched.node_samples.num_blocks(), 4);
        let batched_blocks = batched.node_samples.into_blocks();
        assert_eq!(batched_blocks, per_sample.node_samples.into_blocks());

        let blocks = &batched_blocks[&SLEEPING];
        assert_eq!(blocks.leaf_nodes, [2, 2, 2]);
        assert_eq!(blocks.num_samples, [2, 3, 1]);
        assert_eq!(blocks.block_offsets, [0, 1, 2, 2, 3]);
    }

    #[test]
    fn test_add_leaf_samples_matches_insert_stack() {
        let frames = ["java.lang.Thread.run_[j]", "java.lang.Object.wait_[j]"].map(String::from);
        let (first_samples, more_samples) = ([(1_000, 2)], [(1_000, 1), (1_050, 3)]);

        let mut by_stack = Profiler::new_with_block_width(1_000, 20);
        by_stack.insert_stack("wall", SLEEPING, &frames, &first_samples);
        by_stack.insert_stack("wall", RUNNABLE, &frames, &more_samples);
        let mut by_leaf = Profiler::new_with_block_width(1_000, 20);
        let leaf_node = by_leaf.insert_stack("wall", SLEEPING, &frames, &first_samples);
        assert_eq!(leaf_node, 2);
        by_leaf.add_leaf_samples("wall", RUNNABLE, 2, &more_samples);
        by_stack.finish_build();
        by_leaf.finish_build();
        assert_eq!(
            serde_json::to_string(&by_stack.packed_profiles["wall"]).unwrap(),
            serde_json::to_string(&by_leaf.packed_profiles["wall"]).unwrap()
        );

        // A stack whose samples are all dropped is still inserted, without samples.
        let mut dropped = Profiler::new_with_block_width(1_000, 20);
        let too_late_ms = 1_000 + MAX_PROFILE_DURATION_MS as i64 + 1;
        assert_eq!(
            dropped.insert_stack("wall", SLEEPING, &frames, &[(too_late_ms, 1)]),
            2
        );
        assert!(dropped.profile_builders["wall"].blocks.is_empty());
    }
}
