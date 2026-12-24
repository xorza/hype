use collections::{BitSet, SparseMap, SparseMaps};

use crate::mir::{Block, BlockId, Mir};

/// What some rows of a table have where each block of a body starts, on the ways that lead there.
/// A block that only the one before it leads to starts with what holds where that one ends, and
/// takes no list of its own.
#[derive(Debug)]
pub(crate) struct EntryStates<T, V> {
    lists: SparseMaps<T, V>,
    /// The blocks with no list.
    continued: BitSet<Block>,
}

impl<T, V: Copy + PartialEq> EntryStates<T, V> {
    /// Runs the blocks until nothing more joins where one starts: `pass` makes what holds where a
    /// block starts what holds where it ends, and `join` says what a row has that has the two on two
    /// ways. `state` is what holds where the body starts. A block runs again only when something
    /// joined, which a row does as often as `V` has values at most.
    pub(crate) fn run(
        mir: &Mir,
        row_count: u32,
        state: &mut SparseMap<T, V>,
        join: impl Fn(Option<V>, Option<V>) -> V,
        mut pass: impl FnMut(BlockId, &mut SparseMap<T, V>),
    ) -> Self {
        let block_count = mir.blocks.len();
        let continued = mir.continued();
        let mut lists = SparseMaps::new(block_count, row_count);
        lists.set(Mir::ENTRY.index(), state);
        let mut reached: BitSet<Block> = BitSet::new(block_count);
        let mut queued: BitSet<Block> = BitSet::new(block_count);
        reached.insert(Mir::ENTRY);
        queued.insert(Mir::ENTRY);
        // The first block queued runs first: most lead to later ones alone, which then run once
        // all that leads to them has.
        let mut from = 0;
        loop {
            let first = queued.iter_in(from..block_count).next();
            let Some(mut block) = first else {
                break;
            };
            queued.remove(block);
            state.set(lists.entries(block.index()));
            from = block.index() + 1;
            loop {
                pass(block, state);
                let mut follower = None;
                mir.successors(block, |next| {
                    if continued.contains(next) {
                        follower = Some(next);
                        return;
                    }
                    let is_grown = if reached.contains(next) {
                        lists.join(next.index(), state, &join)
                    } else {
                        reached.insert(next);
                        lists.set(next.index(), state);
                        true
                    };
                    if is_grown {
                        queued.insert(next);
                        from = from.min(next.index());
                    }
                });
                let Some(next) = follower else {
                    break;
                };
                block = next;
            }
        }
        Self { lists, continued }
    }

    /// Goes to each of the body's `block_count` blocks in turn with what holds where it starts, which `pass` makes what holds
    /// where it ends.
    pub(crate) fn visit(
        &self,
        block_count: u32,
        state: &mut SparseMap<T, V>,
        mut pass: impl FnMut(BlockId, &mut SparseMap<T, V>),
    ) {
        for block in (0..block_count).map(BlockId::new) {
            if !self.continued.contains(block) {
                state.set(self.lists.entries(block.index()));
            }
            pass(block, state);
        }
    }
}
