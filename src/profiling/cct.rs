//! Contains all helper struct or functions of a Calling Context Tree (CCT) of a profile.
//! ALL NODE IDS ARE SORTED IN DEPTH-FIRST ORDER.

use super::{ProfileBlocks, ThreadState};
use regex::Regex;
use std::cell::{OnceCell, Ref, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ops::{BitAndAssign, Range};

/// Everything about the frames of a calling context tree.
#[derive(Debug, Clone)]
pub struct Frames {
    /// All unique frame names, indexed by frame id
    frame_names: Vec<String>,
    /// The frame id of every node
    node_frame_ids: Vec<u32>,
    /// The node ids of every frame, lazily initialized
    frame_node_ids: OnceCell<FrameNodeIds>,
}

/// CSR layout: the node ids of frame f are node_ids[offsets[f]..offsets[f + 1]].
#[derive(Debug, Clone)]
struct FrameNodeIds {
    offsets: Vec<u32>,
    node_ids: Vec<u32>,
}

impl FrameNodeIds {
    fn new(node_frame_ids: &[u32], num_frames: usize) -> Self {
        // Count the nodes of every frame, then turn the counts into offsets
        let mut offsets = vec![0u32; num_frames + 1];
        for &frame_id in node_frame_ids {
            offsets[frame_id as usize + 1] += 1;
        }
        for frame_id in 1..offsets.len() {
            offsets[frame_id] += offsets[frame_id - 1];
        }

        // Place every node at the next free offset of its frame
        let mut next_offsets = offsets.clone();
        let mut node_ids = vec![0u32; node_frame_ids.len()];
        for (node_id, &frame_id) in node_frame_ids.iter().enumerate() {
            let next_offset = &mut next_offsets[frame_id as usize];
            node_ids[*next_offset as usize] = node_id as u32;
            *next_offset += 1;
        }

        FrameNodeIds { offsets, node_ids }
    }
}

impl Frames {
    pub fn new(frame_names: Vec<String>, node_frame_ids: Vec<u32>) -> Self {
        Self {
            frame_names,
            node_frame_ids,
            frame_node_ids: OnceCell::new(),
        }
    }

    pub fn frame_names(&self) -> &[String] {
        &self.frame_names
    }

    pub fn node_frame_ids(&self) -> &[u32] {
        &self.node_frame_ids
    }

    /// The nodes whose frame matches the regex.
    pub fn matched_nodes(&self, regex: &Regex) -> MatchedNodes {
        let FrameNodeIds { offsets, node_ids } = self
            .frame_node_ids
            .get_or_init(|| FrameNodeIds::new(&self.node_frame_ids, self.frame_names.len()));

        let mut matched_nodes = MatchedNodes::new(self.node_frame_ids.len());
        for (frame_id, frame_name) in self.frame_names.iter().enumerate() {
            if regex.is_match(frame_name) {
                let frame_offsets = offsets[frame_id] as usize..offsets[frame_id + 1] as usize;
                for &node_id in &node_ids[frame_offsets] {
                    matched_nodes.match_node(node_id);
                }
            }
        }

        // The root is dummy so never matches.
        matched_nodes.unmatch_node(0);
        matched_nodes
    }
}

/// A list of matched nodes as a bitset, where bit v is set if node v is matched.
#[derive(Debug)]
pub struct MatchedNodes {
    bitset: Vec<u64>,
}

impl MatchedNodes {
    fn new(num_nodes: usize) -> Self {
        Self {
            bitset: vec![0u64; num_nodes.div_ceil(64)],
        }
    }

    fn match_node(&mut self, node_id: u32) {
        self.bitset[node_id as usize / 64] |= 1 << (node_id % 64);
    }

    fn unmatch_node(&mut self, node_id: u32) {
        self.bitset[node_id as usize / 64] &= !(1 << (node_id % 64));
    }

    fn match_nodes(&mut self, node_ids: Range<u32>) {
        if node_ids.is_empty() {
            return;
        }
        let first_word_idx = node_ids.start as usize / 64;
        let last_word_idx = (node_ids.end - 1) as usize / 64;
        for word_idx in first_word_idx..=last_word_idx {
            let mut bits = !0u64;
            // The first and last words can have bits outside the range.
            if word_idx == first_word_idx {
                bits &= !0 << (node_ids.start % 64);
            }
            if word_idx == last_word_idx {
                bits &= !0 >> (63 - (node_ids.end - 1) % 64);
            }
            self.bitset[word_idx] |= bits;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.bitset.iter().all(|&word| word == 0)
    }

    /// The first node of the set at or after the node
    fn next_node_id_from(&self, node_id: u32) -> Option<u32> {
        let mut word_idx = node_id as usize / 64;
        let mut word = self.bitset.get(word_idx)? & (!0 << (node_id % 64));
        while word == 0 {
            word_idx += 1;
            word = *self.bitset.get(word_idx)?;
        }
        Some(word_idx as u32 * 64 + word.trailing_zeros())
    }

    /// All matched node ids in depth-first order
    pub fn node_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.bitset
            .iter()
            .enumerate()
            .flat_map(|(word_idx, &word)| {
                let mut word = word;
                std::iter::from_fn(move || {
                    if word == 0 {
                        return None;
                    }
                    let bit = word.trailing_zeros();
                    word &= word - 1;
                    Some(word_idx as u32 * 64 + bit)
                })
            })
    }

    /// The matched nodes that aren't in the subtree of another matched node, in depth-first order
    pub fn shallowest_node_ids<'a>(
        &'a self,
        node_subtree_ends: &'a [u32],
    ) -> impl Iterator<Item = u32> + 'a {
        let mut from_node_id = 0;
        std::iter::from_fn(move || {
            let node_id = self.next_node_id_from(from_node_id)?;
            from_node_id = node_subtree_ends[node_id as usize];
            Some(node_id)
        })
    }

    /// Replace all matched nodes with all nodes in their subtree (excluding themselves), which is
    /// where the next regex of a stack pattern can match.
    pub fn move_into_subtrees(&mut self, node_subtree_ends: &[u32]) {
        let mut from_node_id = 0;
        while let Some(node_id) = self.next_node_id_from(from_node_id) {
            let subtree_end = node_subtree_ends[node_id as usize];
            self.unmatch_node(node_id);
            self.match_nodes(node_id + 1..subtree_end);
            // Skip the nodes just matched, which include the nodes of the set below it
            from_node_id = subtree_end;
        }
    }
}

impl BitAndAssign<&MatchedNodes> for MatchedNodes {
    fn bitand_assign(&mut self, other: &MatchedNodes) {
        for (word, &other_word) in self.bitset.iter_mut().zip(&other.bitset) {
            *word &= other_word;
        }
    }
}

/// Everything about the samples of the nodes.
#[derive(Debug, Clone)]
pub struct NodeSamples {
    /// Total number of nodes.
    num_nodes: usize,
    /// Number of time blocks
    num_blocks: usize,
    /// Thread state -> all time blocks (leaf node #samples)
    blocks: BTreeMap<ThreadState, ProfileBlocks>,
    /// Time block idx range [start, end) where the self samples of the nodes are computed
    block_idx_range: (usize, usize),
    /// Cache: thread state -> the self samples of every node within the block idx range, as prefix
    /// sums. The self samples of node v is prefix_sums[v+1] -  prefix_sums[v]. The total samples of
    /// node v is prefix_sums[node_subtree_ends[v]] - prefix_sums[v].
    node_self_samples_per_thread_state: RefCell<HashMap<ThreadState, Vec<u64>>>,
}

impl NodeSamples {
    pub fn new(
        num_nodes: usize,
        num_blocks: usize,
        blocks: BTreeMap<ThreadState, ProfileBlocks>,
    ) -> Self {
        Self {
            num_nodes,
            num_blocks,
            blocks,
            block_idx_range: (0, num_blocks),
            node_self_samples_per_thread_state: RefCell::new(HashMap::new()),
        }
    }

    pub fn num_blocks(&self) -> usize {
        self.num_blocks
    }

    pub fn into_blocks(self) -> BTreeMap<ThreadState, ProfileBlocks> {
        self.blocks
    }

    pub fn set_block_idx_range(&mut self, block_idx_range: (usize, usize)) {
        if self.block_idx_range != block_idx_range {
            self.block_idx_range = block_idx_range;
            // Drop the #samples cache of another range.
            self.node_self_samples_per_thread_state.get_mut().clear();
        }
    }

    /// The sum of the self samples of the nodes for the thread states.
    pub fn get_nodes_self_samples(
        &self,
        thread_states: &[ThreadState],
        nodes: &MatchedNodes,
    ) -> u64 {
        let mut samples = 0;
        for prefix_sums in self.node_self_samples(thread_states) {
            for node_id in nodes.node_ids() {
                let node_id = node_id as usize;
                samples += prefix_sums[node_id + 1] - prefix_sums[node_id];
            }
        }
        samples
    }

    /// The sum of the total samples of the nodes for the thread states.
    pub fn get_nodes_total_samples(
        &self,
        thread_states: &[ThreadState],
        nodes: &MatchedNodes,
        node_subtree_ends: &[u32],
    ) -> u64 {
        let mut samples = 0;
        for prefix_sums in self.node_self_samples(thread_states) {
            for node_id in nodes.shallowest_node_ids(node_subtree_ends) {
                let subtree_end = node_subtree_ends[node_id as usize] as usize;
                samples += prefix_sums[subtree_end] - prefix_sums[node_id as usize];
            }
        }
        samples
    }

    /// The samples of all nodes for the thread states
    pub fn get_total_samples(&self, thread_states: &[ThreadState]) -> u64 {
        self.node_self_samples(thread_states)
            .iter()
            .map(|prefix_sums| prefix_sums[self.num_nodes])
            .sum()
    }

    /// Retrieve node_self_samples of the specified thread states from the cache. Build the
    /// cache if it does not exist.
    fn node_self_samples(&self, thread_states: &[ThreadState]) -> Vec<Ref<'_, Vec<u64>>> {
        let thread_states = if thread_states.is_empty() {
            &ThreadState::ALL[..]
        } else {
            thread_states
        };

        let mut thread_states: Vec<ThreadState> = thread_states
            .iter()
            .copied()
            .filter(|thread_state| self.blocks.contains_key(thread_state))
            .collect();
        thread_states.sort_unstable();
        thread_states.dedup();

        for &thread_state in &thread_states {
            let cache = &self.node_self_samples_per_thread_state;
            if !cache.borrow().contains_key(&thread_state) {
                let prefix_sums = self.compute_node_self_samples(thread_state);
                cache.borrow_mut().insert(thread_state, prefix_sums);
            }
        }

        thread_states
            .iter()
            .map(|thread_state| {
                Ref::map(self.node_self_samples_per_thread_state.borrow(), |cache| {
                    &cache[thread_state]
                })
            })
            .collect()
    }

    /// Turn all node's self samples within the block idx range into prefix sums.
    fn compute_node_self_samples(&self, thread_state: ThreadState) -> Vec<u64> {
        let end_idx = self.block_idx_range.1.min(self.num_blocks);
        let start_idx = self.block_idx_range.0.min(end_idx);
        let thread_state_blocks = &self.blocks[&thread_state];

        let mut prefix_sums = vec![0u64; self.num_nodes + 1];
        let indices = thread_state_blocks.block_offsets[start_idx]
            ..thread_state_blocks.block_offsets[end_idx];
        for (&node_id, &count) in thread_state_blocks.leaf_nodes[indices.clone()]
            .iter()
            .zip(&thread_state_blocks.num_samples[indices])
        {
            prefix_sums[node_id as usize + 1] += count;
        }
        for node_id in 1..prefix_sums.len() {
            prefix_sums[node_id] += prefix_sums[node_id - 1];
        }

        prefix_sums
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tree of the stacks main;handle;get;hash, main;handle;handle;get;get and main;log;get.
    /// Its nodes 0 to 9 are [root] main handle get hash handle get get log get.
    const NODE_SUBTREE_ENDS: [u32; 10] = [10, 10, 8, 5, 5, 8, 8, 8, 10, 10];

    fn from_node_ids(num_nodes: usize, node_ids: &[u32]) -> MatchedNodes {
        let mut matched_nodes = MatchedNodes::new(num_nodes);
        for &node_id in node_ids {
            matched_nodes.match_node(node_id);
        }
        matched_nodes
    }

    #[test]
    fn test_move_into_subtrees() {
        // get (node 3) and the nested gets (nodes 6 and 7): node 7 is below node 6
        let mut matched_nodes = from_node_ids(10, &[3, 6, 7, 9]);
        matched_nodes.move_into_subtrees(&NODE_SUBTREE_ENDS);
        // Node 9 has no nodes below it
        assert_eq!(matched_nodes.node_ids().collect::<Vec<_>>(), [4, 7]);

        // Every node is a leaf but node 10, whose subtree [10, 150) crosses words of the bitset
        let mut node_subtree_ends: Vec<u32> = (1..=200).collect();
        node_subtree_ends[10] = 150;
        let mut matched_nodes = from_node_ids(200, &[10, 70, 199]);
        matched_nodes.move_into_subtrees(&node_subtree_ends);
        assert_eq!(
            matched_nodes.node_ids().collect::<Vec<_>>(),
            (11..150).collect::<Vec<_>>()
        );

        // Leaves have no nodes below them, at word boundaries and at the end of the bitset
        for num_nodes in [192, 200] {
            let last_node_id = num_nodes as u32 - 1;
            let mut matched_nodes = from_node_ids(num_nodes, &[63, 64, last_node_id]);
            matched_nodes.move_into_subtrees(&(1..=num_nodes as u32).collect::<Vec<u32>>());
            assert!(matched_nodes.is_empty());
        }
    }

    #[test]
    fn test_move_into_subtrees_at_word_boundaries() {
        // (node, end of its subtree): the nodes below it start and end at word boundaries
        for (node_id, subtree_end) in [
            (0, 2),
            (62, 64),
            (62, 65),
            (63, 128),
            (0, 129),
            (4, 190),
            (126, 191),
            (0, 192),
        ] {
            // Every other node is a leaf
            let mut node_subtree_ends: Vec<u32> = (1..=192).collect();
            node_subtree_ends[node_id as usize] = subtree_end;
            let mut matched_nodes = from_node_ids(192, &[node_id]);
            matched_nodes.move_into_subtrees(&node_subtree_ends);
            assert_eq!(
                matched_nodes.node_ids().collect::<Vec<_>>(),
                (node_id + 1..subtree_end).collect::<Vec<_>>(),
                "node {node_id} with subtree end {subtree_end}"
            );
        }
    }

    #[test]
    fn test_shallowest_node_ids() {
        let matched_nodes = from_node_ids(10, &[2, 3, 5, 6, 7, 9]);
        let shallowest: Vec<u32> = matched_nodes
            .shallowest_node_ids(&NODE_SUBTREE_ENDS)
            .collect();
        assert_eq!(shallowest, [2, 9]);
        let matched_nodes = from_node_ids(10, &[3, 6, 7, 9]);
        let shallowest: Vec<u32> = matched_nodes
            .shallowest_node_ids(&NODE_SUBTREE_ENDS)
            .collect();
        assert_eq!(shallowest, [3, 6, 9]);
    }

    #[test]
    fn test_matching_node_ids() {
        // The tree of NODE_SUBTREE_ENDS
        let frame_names = ["[root]", "main", "handle", "get", "hash", "log"].map(String::from);
        let frames = Frames::new(frame_names.to_vec(), vec![0, 1, 2, 3, 4, 2, 3, 3, 5, 3]);
        let node_ids = |pattern: &str| {
            frames
                .matched_nodes(&Regex::new(pattern).unwrap())
                .node_ids()
                .collect::<Vec<_>>()
        };
        assert_eq!(node_ids("handle"), [2, 5]);
        assert_eq!(node_ids("get"), [3, 6, 7, 9]);
        assert_eq!(node_ids("get|hash"), [3, 4, 6, 7, 9]);
        // The root matches no regex
        assert_eq!(node_ids(".*"), (1..10).collect::<Vec<_>>());
    }

    #[test]
    fn test_self_samples_are_kept_within_the_same_block_idx_range() {
        let mut builder = super::super::ProfileBuilder::new();
        let frames = ["main".to_string()];
        builder.insert_stack_batch(ThreadState::AsyncDefault, &frames, [(0, 1), (1, 2)]);
        let mut node_samples = builder.build().node_samples;
        assert_eq!(node_samples.get_total_samples(&[]), 3);

        // Only the states with samples are cached
        let cache = &node_samples.node_self_samples_per_thread_state;
        assert_eq!(
            cache.borrow().keys().collect::<Vec<_>>(),
            [&ThreadState::AsyncDefault]
        );

        // All blocks, the range it starts with
        node_samples.set_block_idx_range((0, 2));
        assert_eq!(
            node_samples
                .node_self_samples_per_thread_state
                .borrow()
                .len(),
            1
        );
        node_samples.set_block_idx_range((1, 2));
        assert!(node_samples
            .node_self_samples_per_thread_state
            .borrow()
            .is_empty());
        assert_eq!(node_samples.get_total_samples(&[]), 2);
    }
}
