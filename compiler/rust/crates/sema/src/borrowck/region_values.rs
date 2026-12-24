use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use collections::{Id, index};

use crate::borrowck::regions::{Element, Outlives, RegionId};

/// What each region of a body holds, as runs of its elements, with an element between each two that
/// it does not hold: as rustc's
/// [`SparseIntervalMatrix`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_index/interval/struct.SparseIntervalMatrix.html)
/// has them.
#[derive(Debug)]
pub(crate) struct RegionValues {
    /// Those of every region, in one buffer.
    runs: Vec<Range<u32>>,
    /// Each region's, by its index. Regions that hold the same as another may share them.
    ranges: Vec<Range<u32>>,
}

/// Finds what the regions hold. A region holds what each it outlives does, so those that outlive each
/// other hold the same, and are found together, once what they outlive beside each other is: by
/// [Tarjan's walk](https://doi.org/10.1137/0201010), which finishes them in that order.
#[derive(Debug)]
struct Solver<'a, O> {
    /// What a region holds of its own.
    own: O,
    /// Where the regions of `shorts` start that each region outlives, by its index, then how many
    /// there are.
    starts: Vec<u32>,
    shorts: &'a [RegionId],
    /// The order each region was met in, from 1 on, or 0 for one not met.
    numbers: Vec<u32>,
    /// The first number of a region met and not solved that a way leads to from each.
    lows: Vec<u32>,
    /// The regions met and not solved.
    open: Vec<RegionId>,
    /// Those the walk stands in, the innermost last, each with the next of `shorts` it goes on to.
    path: Vec<(RegionId, u32)>,
    values: RegionValues,
    is_solved: Vec<bool>,
    /// The runs of the regions being solved, in no order.
    gathered: Vec<Range<u32>>,
}

impl RegionValues {
    /// What `count` regions hold: each what `own` adds for it, and what every one it outlives does.
    pub(crate) fn solve(
        count: u32,
        constraints: &[Outlives],
        own: impl Fn(RegionId, &mut Vec<Range<u32>>),
    ) -> Self {
        let region_count = index::to_usize(count);
        let mut by_long: Vec<Outlives> = constraints.to_vec();
        by_long.sort_unstable_by_key(|constraint| (constraint.long, constraint.short));
        by_long.dedup_by_key(|constraint| (constraint.long, constraint.short));
        let shorts: Vec<RegionId> = by_long.iter().map(|constraint| constraint.short).collect();
        let starts = (0..=count).map(|region| {
            index::from_usize(by_long.partition_point(|by| by.long.index() < region))
        });
        let mut solver = Solver {
            own,
            starts: starts.collect(),
            shorts: &shorts,
            numbers: vec![0; region_count],
            lows: vec![0; region_count],
            open: Vec::new(),
            path: Vec::new(),
            values: Self {
                runs: Vec::new(),
                ranges: vec![0..0; region_count],
            },
            is_solved: vec![false; region_count],
            gathered: Vec::new(),
        };
        let mut met_count = 0;
        for region in (0..count).map(RegionId::new) {
            solver.solve(region, &mut met_count);
        }
        solver.values
    }

    /// The runs of a region, in the order of the elements.
    pub(crate) fn runs(&self, region: RegionId) -> &[Range<u32>] {
        let run = &self.ranges[index::to_usize(region.index())];
        &self.runs[index::to_usize(run.start)..index::to_usize(run.end)]
    }

    pub(crate) fn contains(&self, region: RegionId, element: Id<Element>) -> bool {
        let runs = self.runs(region);
        let after = runs.partition_point(|run| run.end <= element.index());
        runs.get(after)
            .is_some_and(|run| run.start <= element.index())
    }
}

impl<O: Fn(RegionId, &mut Vec<Range<u32>>)> Solver<'_, O> {
    /// Solves a region and every one it outlives, those not solved yet.
    fn solve(&mut self, region: RegionId, met_count: &mut u32) {
        if self.numbers[index::to_usize(region.index())] == 0 {
            self.meet(region, met_count);
        }
        while let Some((region, next)) = self.path.last_mut() {
            let region = *region;
            let slot = index::to_usize(region.index());
            if *next < self.starts[slot + 1] {
                let short = self.shorts[index::to_usize(*next)];
                *next += 1;
                let short_slot = index::to_usize(short.index());
                if self.numbers[short_slot] == 0 {
                    self.meet(short, met_count);
                } else if !self.is_solved[short_slot] {
                    self.lows[slot] = self.lows[slot].min(self.numbers[short_slot]);
                }
                continue;
            }
            self.path.pop();
            if let Some(&(before, _)) = self.path.last() {
                let before = index::to_usize(before.index());
                self.lows[before] = self.lows[before].min(self.lows[slot]);
            }
            if self.lows[slot] == self.numbers[slot] {
                self.close(region);
            }
        }
    }

    fn meet(&mut self, region: RegionId, met_count: &mut u32) {
        *met_count += 1;
        let slot = index::to_usize(region.index());
        self.numbers[slot] = *met_count;
        self.lows[slot] = *met_count;
        self.open.push(region);
        self.path.push((region, self.starts[slot]));
    }

    /// Finds what `first` holds and those met after it that are open, which outlive each other.
    fn close(&mut self, first: RegionId) {
        let is_first = |&region: &RegionId| region == first;
        let start = self.open.iter().rposition(is_first);
        let start = start.expect("a region met is open until it is solved");
        self.gathered.clear();
        // The regions these outlive, while all that hold anything share one range.
        let mut shared = Some(0..0);
        for nth in start..self.open.len() {
            let region = self.open[nth];
            let slot = index::to_usize(region.index());
            (self.own)(region, &mut self.gathered);
            for at in self.starts[slot]..self.starts[slot + 1] {
                let short = self.shorts[index::to_usize(at)];
                let range = self.values.ranges[index::to_usize(short.index())].clone();
                // One of those being solved holds nothing yet.
                if range.is_empty() || shared.as_ref() == Some(&range) {
                    continue;
                }
                shared = match shared {
                    Some(none) if none.is_empty() => Some(range),
                    _ => None,
                };
                self.gathered.extend_from_slice(self.values.runs(short));
            }
        }
        let range = match shared {
            Some(range) if self.gathered.len() == range.len() => range,
            _ => self.join_gathered(),
        };
        for &region in &self.open[start..] {
            let slot = index::to_usize(region.index());
            self.values.ranges[slot] = range.clone();
            self.is_solved[slot] = true;
        }
        self.open.truncate(start);
    }

    /// Adds the runs gathered to the buffer, those that overlap or touch as one.
    fn join_gathered(&mut self) -> Range<u32> {
        self.gathered.sort_unstable_by_key(|run| run.start);
        let runs = &mut self.values.runs;
        let start = runs.len();
        for run in self.gathered.drain(..) {
            match runs[start..].last_mut() {
                Some(last) if run.start <= last.end => last.end = last.end.max(run.end),
                _ => runs.push(run),
            }
        }
        index::from_usize(start)..index::from_usize(runs.len())
    }
}

#[cfg(test)]
#[expect(clippy::single_range_in_vec_init, reason = "a region may hold one run")]
mod tests {
    use super::*;
    use crate::mir::{Mir, Point};

    /// The runs of each region, where `outlives` has a long region and a short one each.
    fn solved(
        own: &[&[Range<u32>]],
        outlives: &[(u32, u32)],
    ) -> (RegionValues, Vec<Vec<Range<u32>>>) {
        let at = Point {
            block: Mir::ENTRY,
            statement: 0,
        };
        let constraints: Vec<Outlives> = outlives
            .iter()
            .map(|&(long, short)| Outlives {
                long: RegionId::new(long),
                short: RegionId::new(short),
                at,
            })
            .collect();
        let count = index::from_usize(own.len());
        let values = RegionValues::solve(count, &constraints, |region, runs| {
            runs.extend_from_slice(own[index::to_usize(region.index())]);
        });
        let runs = (0..count).map(|region| values.runs(RegionId::new(region)).to_vec());
        let runs = runs.collect();
        (values, runs)
    }

    #[test]
    fn a_region_holds_what_each_it_outlives_does() {
        // 0 outlives 1 and 2, whose runs touch and overlap, and 1 outlives 3.
        let own: [&[Range<u32>]; 5] = [&[9..10], &[0..2, 5..6], &[2..3, 5..8], &[20..21], &[]];
        let (values, runs) = solved(&own, &[(0, 1), (0, 2), (1, 3), (0, 1)]);
        assert_eq!(runs[0], [0..3, 5..8, 9..10, 20..21]);
        assert_eq!(runs[1], [0..2, 5..6, 20..21]);
        assert_eq!(runs[2], [2..3, 5..8]);
        assert_eq!(runs[3..], [vec![20..21], vec![]]);
        let held = (0..25).filter(|&element| values.contains(RegionId::new(1), Id::new(element)));
        assert_eq!(held.collect::<Vec<_>>(), [0, 1, 5, 20]);
        assert!(!values.contains(RegionId::new(4), Id::new(0)));
    }

    #[test]
    fn regions_that_outlive_each_other_hold_the_same() {
        // 0 to 1 to 2 to 0 is a cycle, met from 0 and from 4, and 2 outlives 3 beside it. 5 is
        // in one with itself.
        let own: [&[Range<u32>]; 6] = [&[0..1], &[], &[4..5], &[7..8], &[1..2], &[3..4]];
        let (values, runs) = solved(&own, &[(0, 1), (1, 2), (2, 0), (2, 3), (4, 1), (5, 5)]);
        let cycle = vec![0..1, 4..5, 7..8];
        assert_eq!(runs[..3], [cycle.clone(), cycle.clone(), cycle]);
        assert_eq!(runs[3..], [vec![7..8], vec![0..2, 4..5, 7..8], vec![3..4]]);
        assert_eq!(values.ranges[0], values.ranges[2]);
    }

    #[test]
    fn a_region_with_nothing_of_its_own_shares_the_runs_of_the_one_it_outlives() {
        let own: [&[Range<u32>]; 4] = [&[], &[], &[2..4, 6..7], &[]];
        // 0 outlives 1, 1 both 2 and 3, and 3 nothing.
        let (values, runs) = solved(&own, &[(0, 1), (1, 2), (1, 3), (0, 2)]);
        assert_eq!(runs[0], [2..4, 6..7]);
        assert_eq!(values.runs.len(), 2);
        assert_eq!(values.ranges[..3], [0..2, 0..2, 0..2]);
    }
}
