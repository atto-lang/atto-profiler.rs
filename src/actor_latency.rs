//! Timing projection of an independently checked actor-trace.v2 receipt.
//! Not a lifecycle checker, clock collector, or authentication mechanism.
use crate::evidence::{Digest, Session};
use std::collections::BTreeMap;

const MAX: usize = 100_000;
const JSON_SAFE_MAX: u64 = (1 << 53) - 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Emission { Online, Reconstructed }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Subject { CompiledGuest, RuntimeHost, Reference }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Binding {
    pub session: Session,
    pub trace: Digest,
    pub clock: Digest,
    pub sidecar: Digest,
    pub emission: Emission,
    pub subject: Subject,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase { Accept, Start, Complete, Discard }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event<'a> {
    pub seq: u64,
    pub actor: &'a str,
    pub generation: u64,
    pub message: &'a str,
    pub receiver: Option<&'a str>,
    pub phase: Phase,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Time {
    pub seq: u64,
    /// Nanoseconds from a single independently calibrated monotonic domain.
    pub ns: u64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Identity, UnsupportedEvidence, Incomplete, Budget, InvalidEvent,
    Sequence, MissingTiming, ClockRegression, Lifecycle, Overflow, OracleCounts,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Metric {
    pub count: u64,
    pub sum_ns: u128,
    pub max_ns: u64,
}
impl Metric {
    fn add(&mut self, duration: u64) -> Result<(), Error> {
        self.count = self.count.checked_add(1).ok_or(Error::Overflow)?;
        self.sum_ns = self.sum_ns.checked_add(u128::from(duration)).ok_or(Error::Overflow)?;
        self.max_ns = self.max_ns.max(duration);
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Summary {
    pub queue: Metric,
    pub handler_elapsed: Metric,
    pub discarded_queue: Metric,
}
/// Counts from the separately executed canonical lifecycle checker.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OracleCounts {
    pub admitted: u64,
    pub completed: u64,
    pub discarded: u64,
}
#[derive(Clone, Copy)]
struct Pending<'a> {
    actor: &'a str, generation: u64, accepted: u64,
    started: Option<(&'a str, u64)>, settled: bool,
}

fn valid_id(s: &str) -> bool {
    let mut b = s.bytes();
    s.len() <= 128 && b.next().is_some_and(|x| x.is_ascii_alphanumeric())
        && b.all(|x| x.is_ascii_alphanumeric() || b"._:@#-".contains(&x))
}

/// A caller must independently run the canonical trace checker and verify
/// both trace/clock digests, exact source/build and the timing provenance.
/// The supplied event projection includes all four DATA event kinds in order.
/// A clock sidecar has exactly one observation per projected event. It must
/// not be synthesized from sequence indices or a reconstructed history.
/// Counts and elapsed sums are not CPU time or non-overlapping wall time.
pub fn summarize<'a>(
    trace: Binding,
    timing: Binding,
    complete: bool,
    dropped: u64,
    full_event_count: u64,
    oracle: OracleCounts,
    events: &[Event<'a>],
    times: &[Time],
) -> Result<Summary, Error> {
    if trace != timing || trace.session.validate().is_err()
        || trace.trace == [0; 32] || trace.clock == [0; 32] || trace.sidecar == [0; 32]
    {
        return Err(Error::Identity);
    }
    if trace.emission != Emission::Online || trace.subject == Subject::Reference {
        return Err(Error::UnsupportedEvidence);
    }
    if !complete || dropped != 0 || full_event_count == 0 {
        return Err(Error::Incomplete);
    }
    if full_event_count > MAX as u64 || events.len() > MAX || times.len() > MAX {
        return Err(Error::Budget);
    }
    if oracle.admitted > full_event_count
        || oracle.completed.checked_add(oracle.discarded) != Some(oracle.admitted)
    {
        return Err(Error::OracleCounts);
    }
    if events.len() != times.len() { return Err(Error::MissingTiming); }
    let mut pending: BTreeMap<&str, Pending<'a>> = BTreeMap::new();
    let mut previous = None;
    let mut result = Summary::default();
    for (event, time) in events.iter().zip(times) {
        if event.seq >= full_event_count || previous.is_some_and(|p| event.seq <= p) {
            return Err(Error::Sequence);
        }
        previous = Some(event.seq);
        if time.seq != event.seq { return Err(Error::MissingTiming); }
        let needs_receiver = matches!(event.phase, Phase::Start | Phase::Complete);
        if !valid_id(event.actor) || !valid_id(event.message)
            || event.generation == 0 || event.generation > JSON_SAFE_MAX
            || needs_receiver != event.receiver.is_some()
            || event.receiver.is_some_and(|r| !valid_id(r))
        {
            return Err(Error::InvalidEvent);
        }
        if event.phase == Phase::Accept {
            if pending.contains_key(event.message) { return Err(Error::Lifecycle); }
            pending.insert(event.message, Pending {
                actor: event.actor, generation: event.generation, accepted: time.ns,
                started: None, settled: false,
            });
            continue;
        }
        let msg = pending.get_mut(event.message).ok_or(Error::Lifecycle)?;
        if msg.actor != event.actor || msg.generation != event.generation || msg.settled {
            return Err(Error::Lifecycle);
        }
        match event.phase {
            Phase::Start => {
                if msg.started.is_some() { return Err(Error::Lifecycle); }
                let duration = time.ns.checked_sub(msg.accepted).ok_or(Error::ClockRegression)?;
                result.queue.add(duration)?;
                msg.started = Some((event.receiver.ok_or(Error::InvalidEvent)?, time.ns));
            }
            Phase::Complete => {
                let (receiver, start) = msg.started.ok_or(Error::Lifecycle)?;
                if Some(receiver) != event.receiver { return Err(Error::Lifecycle); }
                let duration = time.ns.checked_sub(start).ok_or(Error::ClockRegression)?;
                result.handler_elapsed.add(duration)?;
                msg.settled = true;
            }
            Phase::Discard => {
                if msg.started.is_some() { return Err(Error::Lifecycle); }
                let duration = time.ns.checked_sub(msg.accepted).ok_or(Error::ClockRegression)?;
                result.discarded_queue.add(duration)?;
                msg.settled = true;
            }
            Phase::Accept => return Err(Error::Lifecycle),
        }
    }
    if pending.values().any(|m| !m.settled) { return Err(Error::Incomplete); }
    if pending.len() as u64 != oracle.admitted
        || result.queue.count != oracle.completed
        || result.handler_elapsed.count != oracle.completed
        || result.discarded_queue.count != oracle.discarded
    {
        return Err(Error::OracleCounts);
    }
    // An empty DATA projection is legitimate for an otherwise verified trace.
    // Its zero counts are not a positive latency observation.
    Ok(result)
}
