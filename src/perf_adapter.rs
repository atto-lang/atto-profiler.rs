//! Explicit typed boundary for legacy Atto perf Event, not the profiler ABI.
//! No direct ordinal casts or implied authentication.
use crate::{abi::{Kind, Record}, evidence::{Digest, Session, Instrumentation},
    guest::{Probe, ProbeKind}, retained::Clock};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Binding, Kind, Probe, Site, Fields, Unit, Timing, Unsupported }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unit { MonotonicNanoseconds, Cycles, Unknown }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Binding {
    pub session: Session,
    pub registry: Digest,
    pub producer: [u8;16],
    pub clock: Digest,
    pub timing_receipt: Digest,
    pub stream: u64,
    pub unit: Unit,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RawEvent {
    pub kind: i64,
    pub trace_id: i64,
    pub span_id: i64,
    pub parent_span_id: i64,
    pub probe_id: i64,
    pub elapsed: i64,
    pub value: i64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SiteBinding {
    pub site: u32,
    pub probe: u32,
    pub clock: Clock,
    pub sampling_divisor: u32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Timing {
    /// A separately verified normalized interval, not inferred from raw zero.
    Exact { start_ns: u64, end_ns: u64 },
    MissingOrAmbiguous,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpanProjection {
    /// The narrow v1 ABI projection. Must retain metadata alongside it.
    pub record: Record,
    pub source: RawEvent,
    pub binding: Binding,
    pub timing: Timing,
}
fn kind(n: i64) -> Result<ProbeKind, Error> {
    match n {
        1 => Ok(ProbeKind::Span), 2 => Ok(ProbeKind::Counter),
        3 => Ok(ProbeKind::Gauge), 4 => Ok(ProbeKind::Instant),
        _ => Err(Error::Kind),
    }
}
/// A deliberately narrow bridge: the current registry and v1 binary format
/// support wall elapsed spans here. All other kinds stay unsupported, not
/// allocation/free/sample events. Caller must independently validate the
/// registry, site map, sequence, capture receipt, interval and provenance.
pub fn project_span(binding: Binding, event_binding: Binding,
    probe: Probe<'_>, site: SiteBinding, sequence: u64,
    raw: RawEvent, timing: Timing) -> Result<SpanProjection, Error> {
    if binding != event_binding || binding.session.validate().is_err()
        || binding.session.instrumentation != Instrumentation::ProfileProbes
        || binding.registry == [0;32] || binding.producer == [0;16]
        || binding.clock == [0;32] || binding.timing_receipt == [0;32] || binding.stream == 0
    { return Err(Error::Binding); }
    let event_kind = kind(raw.kind)?;
    if probe.id == 0 || probe.id > i32::MAX as u32 || raw.probe_id != i64::from(probe.id)
        || event_kind != probe.kind
        || !(1..=65536).contains(&probe.sampling_divisor)
    { return Err(Error::Probe); }
    if site.site == 0 || site.site > i32::MAX as u32 || site.probe != probe.id
        || site.sampling_divisor != probe.sampling_divisor
    { return Err(Error::Site); }
    if event_kind != ProbeKind::Span || site.clock != Clock::Wall {
        return Err(Error::Unsupported);
    }
    if binding.unit != Unit::MonotonicNanoseconds { return Err(Error::Unit); }
    if raw.trace_id <= 0 || raw.span_id <= 0 || raw.parent_span_id < 0
        || raw.parent_span_id == raw.span_id || raw.elapsed < 0
    { return Err(Error::Fields); }
    let Timing::Exact {start_ns, end_ns} = timing else { return Err(Error::Timing); };
    let elapsed = end_ns.checked_sub(start_ns).ok_or(Error::Timing)?;
    if elapsed != raw.elapsed as u64 { return Err(Error::Timing); }
    let record = Record { kind: Kind::SpanDuration, stream: binding.stream, sequence,
        timestamp: end_ns, site: u64::from(site.site), identity: 0, generation: 0,
        value: elapsed };
    record.validate().map_err(|_| Error::Fields)?;
    Ok(SpanProjection { record, source: raw, binding, timing })
}
