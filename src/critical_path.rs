//! Offline weighted dependency DAG analysis, not a causal intervention estimate.
//! Inputs must be independently qualified, non-overlapping work segments in one
//! clock domain. The routine cannot establish those producer-side assumptions.
use std::collections::{BTreeMap, BTreeSet};

const MAX_NODES: usize = 100_000;
const MAX_EDGES: usize = 400_000;

#[derive(Clone, Copy, Debug)]
pub struct Segment<'a> {
    pub id: u64,
    pub work_ns: u64,
    pub predecessors: &'a [u64],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub work_ns: u128,
    pub segments: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Incomplete,
    Budget,
    Identity,
    Dependency,
}

#[derive(Clone, Copy)]
struct Entry {
    total: u128,
    predecessor: Option<u64>,
}

/// Dynamic programming over a topologically ordered, complete supplied DAG.
/// Ties choose the smallest predecessor ID, then the smallest terminal ID.
/// Missing observations are not zero-cost work.
pub fn critical_path(
    segments: &[Segment<'_>],
    complete: bool,
    dropped: u64,
) -> Result<Option<Path>, Error> {
    if !complete || dropped != 0 {
        return Err(Error::Incomplete);
    }
    if segments.len() > MAX_NODES {
        return Err(Error::Budget);
    }
    let mut entries: BTreeMap<u64, Entry> = BTreeMap::new();
    let mut terminal: Option<(u128, u64)> = None;
    let mut edge_count = 0usize;
    for segment in segments {
        if segment.id == 0 || entries.contains_key(&segment.id) {
            return Err(Error::Identity);
        }
        edge_count = edge_count
            .checked_add(segment.predecessors.len())
            .filter(|count| *count <= MAX_EDGES)
            .ok_or(Error::Budget)?;
        let mut seen = BTreeSet::new();
        let mut best: Option<(u128, u64)> = None;
        for &id in segment.predecessors {
            if !seen.insert(id) {
                return Err(Error::Dependency);
            }
            let prior = entries.get(&id).ok_or(Error::Dependency)?;
            if best.is_none_or(|(total, old)| {
                prior.total > total || (prior.total == total && id < old)
            }) {
                best = Some((prior.total, id));
            }
        }
        let total = best.map_or(0, |(total, _)| total) + u128::from(segment.work_ns);
        entries.insert(
            segment.id,
            Entry {
                total,
                predecessor: best.map(|(_, id)| id),
            },
        );
        if terminal.is_none_or(|(old, id)| total > old || (total == old && segment.id < id)) {
            terminal = Some((total, segment.id));
        }
    }
    let Some((work_ns, end)) = terminal else {
        return Ok(None);
    };
    let mut segments = Vec::new();
    let mut current = Some(end);
    while let Some(id) = current {
        segments.push(id);
        current = entries[&id].predecessor;
    }
    segments.reverse();
    Ok(Some(Path { work_ns, segments }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fork_join_is_not_sum_of_parallel_work() {
        let segments = [
            Segment { id: 1, work_ns: 2, predecessors: &[] },
            Segment { id: 2, work_ns: 5, predecessors: &[1] },
            Segment { id: 3, work_ns: 7, predecessors: &[1] },
            Segment { id: 4, work_ns: 3, predecessors: &[2, 3] },
        ];
        assert_eq!(
            critical_path(&segments, true, 0),
            Ok(Some(Path { work_ns: 12, segments: vec![1, 3, 4] }))
        );
        assert_eq!(critical_path(&segments, false, 0), Err(Error::Incomplete));
        assert_eq!(critical_path(&segments, true, 1), Err(Error::Incomplete));
        assert_eq!(critical_path(&segments[1..], true, 0), Err(Error::Dependency));
        assert_eq!(critical_path(&[], true, 0), Ok(None));
        assert_eq!(critical_path(&[segments[0], segments[0]], true, 0), Err(Error::Identity));
        let duplicate = Segment { id: 5, work_ns: 1, predecessors: &[1, 1] };
        assert_eq!(critical_path(&[segments[0], duplicate], true, 0), Err(Error::Dependency));
    }

    #[test]
    fn all_four_node_dags_agree_with_independent_path_enumeration() {
        let pairs = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
        for graph in 0u8..64 {
            let mut parents: [Vec<u64>; 4] = core::array::from_fn(|_| Vec::new());
            for (bit, &(i, j)) in pairs.iter().enumerate() {
                if graph & (1 << bit) != 0 {
                    parents[j].push(i as u64 + 1);
                }
            }
            for weights in 0u8..16 {
                let segments: Vec<_> = (0..4).map(|i| Segment {
                    id: i as u64 + 1,
                    work_ns: if weights & (1 << i) == 0 { 0 } else { u64::MAX },
                    predecessors: &parents[i],
                }).collect();
                // Enumerate every nonempty ordered subset; DAG paths follow index order.
                let mut expected = 0u128;
                for subset in 1u8..16 {
                    let path: Vec<_> = (0..4).filter(|i| subset & (1 << i) != 0).collect();
                    if path.windows(2).all(|pair| parents[pair[1]].contains(&(pair[0] as u64 + 1))) {
                        let weight = path.iter().map(|&i| u128::from(segments[i].work_ns)).sum();
                        expected = expected.max(weight);
                    }
                }
                let got = critical_path(&segments, true, 0).unwrap().unwrap();
                assert_eq!(got.work_ns, expected);
                assert!(got.segments.windows(2).all(|p| parents[p[1] as usize - 1].contains(&p[0])));
                let witness: u128 = got.segments.iter().map(|&id| u128::from(segments[id as usize - 1].work_ns)).sum();
                assert_eq!(witness, got.work_ns);
            }
        }
    }
}
