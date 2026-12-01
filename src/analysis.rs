//! Bounded reference analysis. No race detector or causal inference from time.
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnalysisError {
    TooManyEvents,
    InvalidEdge,
    Cycle,
    InvalidAccess,
    Incomplete,
    InvalidBaseline,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Access {
    pub event: usize,
    pub actor: u64,
    pub allocation: u64,
    pub generation: u64,
    pub offset: u64,
    pub bytes: u64,
    pub write: bool,
    pub atomic: bool,
}

/// Independently supplied synchronization/program-order edges only.
/// At most 256 events; transitive closure is a bounded host reference model.
pub struct HappensBefore {
    reach: Vec<Vec<bool>>,
}

impl HappensBefore {
    pub fn new(events: usize, edges: &[(usize, usize)]) -> Result<Self, AnalysisError> {
        if events > 256 || edges.len() > 65_536 {
            return Err(AnalysisError::TooManyEvents);
        }
        let mut reach = vec![vec![false; events]; events];
        let mut seen = BTreeSet::new();
        for &(a, b) in edges {
            if a >= events || b >= events || a == b || !seen.insert((a,b)) {
                return Err(AnalysisError::InvalidEdge);
            }
            reach[a][b] = true;
        }
        for k in 0..events {
            for i in 0..events {
                if reach[i][k] {
                    for j in 0..events {
                        let via = reach[k][j];
                        reach[i][j] |= via;
                    }
                }
            }
        }
        if (0..events).any(|i| reach[i][i]) {
            return Err(AnalysisError::Cycle);
        }
        Ok(Self { reach })
    }

    /// A candidate conflicting unordered pair, not a confirmed race.
    /// Missing synchronization evidence prevents a negative conclusion.
    /// Actor identity is attribution only; it does not establish serialization.
    /// Explicit verified program-order or synchronization edges are required.
    pub fn candidate(&self, a: Access, b: Access, complete: bool) -> Result<bool, AnalysisError> {
        let end_a = a.offset.checked_add(a.bytes).ok_or(AnalysisError::InvalidAccess)?;
        let end_b = b.offset.checked_add(b.bytes).ok_or(AnalysisError::InvalidAccess)?;
        if a.event >= self.reach.len() || b.event >= self.reach.len() || a.event == b.event
            || a.bytes == 0 || b.bytes == 0 || a.actor == 0 || b.actor == 0
            || a.allocation == 0 || b.allocation == 0 || a.generation == 0 || b.generation == 0
        {
            return Err(AnalysisError::InvalidAccess);
        }
        if !complete {
            return Err(AnalysisError::Incomplete);
        }
        Ok(a.allocation == b.allocation && a.generation == b.generation
            && a.offset < end_b && b.offset < end_a && (a.write || b.write)
            && !(a.atomic && b.atomic) && !self.reach[a.event][b.event]
            && !self.reach[b.event][a.event])
    }
}

/// Flag an observed metric at or above a rational multiple of a positive
/// baseline. The caller must validate equivalent workloads and evidence.
/// Not a statistical significance test; zero baseline is explicitly unknown.
pub fn exceeds_ratio(value: u64, baseline: u64, numerator: u64, denominator: u64)
    -> Result<bool, AnalysisError>
{
    if baseline == 0 || denominator == 0 || numerator <= denominator {
        return Err(AnalysisError::InvalidBaseline);
    }
    Ok(u128::from(value) * u128::from(denominator)
        >= u128::from(baseline) * u128::from(numerator))
}
