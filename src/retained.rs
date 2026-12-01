//! Host-side structural comparison of compiler probe obligations and lowered census.
//! Neither input is authenticated here. No guest compiler or IR parser.
use crate::evidence::Digest;
use std::collections::{BTreeMap, BTreeSet};

const MAX_SITES: usize = 4096;
const MAX_EDGES: usize = 65536;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Edge {
    Entry,
    Return,
    Throw,
    Raise,
    Panic,
    Cancel,
    Suspend,
    Resume,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Clock {
    Wall,
    Active,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Off,
    Aot,
    Hybrid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub typed_ir: Digest,
    pub plan: Digest,
    pub registry: Digest,
    pub artifact: Digest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Site {
    pub id: u32,
    pub probe: u32,
    pub clock: Clock,
    pub sampling_divisor: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Obligation {
    pub site: u32,
    /// Concrete edge ordinal in the independently enumerated obligation map.
    /// Multiple concrete exits can have the same edge class.
    pub edge_id: u32,
    pub edge: Edge,
    pub probe: u32,
    pub clock: Clock,
    pub sampling_divisor: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Plan<'a> {
    pub identity: Identity,
    pub mode: Mode,
    pub sites: &'a [Site],
    pub obligations: &'a [Obligation],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Census<'a> {
    pub identity: Identity,
    /// Must be independently derived from retained instructions and linkage.
    pub retained: &'a [Obligation],
    pub linked_probe_runtime: bool,
    pub reads_probe_clock: bool,
    pub runtime_source_compilation: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Identity,
    Budget,
    OffFootprint,
    RuntimeCompilation,
    UnsupportedMode,
    InvalidSite,
    DuplicateSite,
    InvalidEdge,
    DuplicateEdge,
    IncompleteSite,
    MissingRuntime,
    Mismatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructuralMatch {
    pub sites: usize,
    pub edges: usize,
}

fn positive_int32(n: u32) -> bool {
    n != 0 && n <= i32::MAX as u32
}

fn edge_map(
    rows: &[Obligation],
    sites: &BTreeMap<u32, Site>,
) -> Result<BTreeMap<(u32, u32), Obligation>, Error> {
    let mut map = BTreeMap::new();
    for &row in rows {
        let site = sites.get(&row.site).ok_or(Error::InvalidEdge)?;
        if !positive_int32(row.edge_id)
            || row.probe != site.probe
            || row.clock != site.clock
            || row.sampling_divisor != site.sampling_divisor
        {
            return Err(Error::InvalidEdge);
        }
        if map.insert((row.site, row.edge_id), row).is_some() {
            return Err(Error::DuplicateEdge);
        }
    }
    Ok(map)
}

/// Compares exact concrete edge keys, not just classes or counts.
/// A match certifies only consistency of the declared inputs. The compiler
/// must independently establish all obligations, actual retained instructions,
/// linkage, artifact digests, and semantic preservation.
pub fn verify(plan: Plan<'_>, census: Census<'_>) -> Result<StructuralMatch, Error> {
    let id = plan.identity;
    if id != census.identity || [id.typed_ir, id.plan, id.registry, id.artifact].contains(&[0; 32]) {
        return Err(Error::Identity);
    }
    if plan.sites.len() > MAX_SITES || plan.obligations.len() > MAX_EDGES
        || census.retained.len() > MAX_EDGES
    {
        return Err(Error::Budget);
    }
    if census.runtime_source_compilation {
        return Err(Error::RuntimeCompilation);
    }
    if plan.mode == Mode::Off {
        if !plan.sites.is_empty() || !plan.obligations.is_empty()
            || !census.retained.is_empty() || census.linked_probe_runtime || census.reads_probe_clock
        {
            return Err(Error::OffFootprint);
        }
        return Ok(StructuralMatch { sites: 0, edges: 0 });
    }
    // No baseline-authenticated JIT specialization comparison in this pilot.
    if plan.mode == Mode::Hybrid {
        return Err(Error::UnsupportedMode);
    }
    if plan.sites.is_empty() && (census.linked_probe_runtime || census.reads_probe_clock) {
        return Err(Error::OffFootprint);
    }
    if !plan.sites.is_empty() && (!census.linked_probe_runtime || !census.reads_probe_clock) {
        return Err(Error::MissingRuntime);
    }
    let mut sites = BTreeMap::new();
    for &site in plan.sites {
        if !positive_int32(site.id) || !positive_int32(site.probe)
            || !(1..=65536).contains(&site.sampling_divisor)
        {
            return Err(Error::InvalidSite);
        }
        if sites.insert(site.id, site).is_some() {
            return Err(Error::DuplicateSite);
        }
    }
    let expected = edge_map(plan.obligations, &sites)?;
    let actual = edge_map(census.retained, &sites)?;
    let mut classes: BTreeMap<u32, BTreeSet<Edge>> = BTreeMap::new();
    for row in expected.values() {
        classes.entry(row.site).or_default().insert(row.edge);
    }
    for id in sites.keys() {
        let edges = classes.get(id).ok_or(Error::IncompleteSite)?;
        if !edges.contains(&Edge::Entry)
            || !edges.iter().any(|e| matches!(e, Edge::Return | Edge::Throw | Edge::Raise | Edge::Panic | Edge::Cancel))
            || edges.contains(&Edge::Suspend) != edges.contains(&Edge::Resume)
        {
            return Err(Error::IncompleteSite);
        }
    }
    if actual != expected {
        return Err(Error::Mismatch);
    }
    Ok(StructuralMatch { sites: sites.len(), edges: expected.len() })
}
