//! Candidate single-ticket wait timing projection. No runtime capture or wire ABI.
//! Independent authentication of the source, clock and complete capture is required.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub execution: u64,
    pub generation: u64,
    pub domain: u64,
    pub ticket: u64,
    pub clock: [u8; 32],
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome { Ready, Cancelled, Failed }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DispatchKind { GuestReady, Cleanup }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge { Wake(Outcome), Dispatch(DispatchKind), RetireWithoutDispatch }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub identity: Identity,
    pub sequence: u64,
    pub ns: u64,
    pub edge: Edge,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Identity, Reason, Sequence, ClockRegression, Transition, Loss, Invalid, Finished }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Timing {
    pub raw_reason: u32,
    pub outcome: Outcome,
    pub wait_ns: u64,
    /// Ready guest scheduling delay only; cleanup is not a guest resume.
    pub ready_queue_ns: Option<u64>,
    pub cleanup_queue_ns: Option<u64>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State { Waiting, Woken(Outcome, u64), Finished, Invalid }
/// Single-owner bounded state; no allocation, clock reads or observer callbacks.
/// Sequence zero is the independently observed park. No fast-path synthesis.
pub struct Wait {
    identity: Identity,
    raw_reason: u32,
    started: u64,
    next: u64,
    state: State,
}
impl Wait {
    pub fn begin(identity: Identity, raw_reason: u32, ns: u64) -> Result<Self, Error> {
        if identity.execution == 0 || identity.generation == 0 || identity.domain == 0
            || identity.ticket == 0 || identity.clock == [0; 32] { return Err(Error::Identity); }
        // NONE, cooperative runnable requeue and debug pause are not ticket waits.
        // Future IDs retain their raw value; they must not be assigned a known category.
        if matches!(raw_reason, 0 | 9 | 10) { return Err(Error::Reason); }
        Ok(Self { identity, raw_reason, started: ns, next: 1, state: State::Waiting })
    }
    pub fn mark_loss(&mut self) -> Result<(), Error> {
        match self.state {
            State::Finished => Err(Error::Finished),
            State::Invalid => Err(Error::Invalid),
            _ => { self.state = State::Invalid; Err(Error::Loss) }
        }
    }
    pub fn accept(&mut self, event: Event) -> Result<Option<Timing>, Error> {
        match self.state {
            State::Finished => return Err(Error::Finished),
            State::Invalid => return Err(Error::Invalid),
            _ => {}
        }
        let result = self.advance(event);
        if result.is_err() { self.state = State::Invalid; }
        result
    }
    fn advance(&mut self, event: Event) -> Result<Option<Timing>, Error> {
        if event.identity != self.identity { return Err(Error::Identity); }
        if event.sequence != self.next { return Err(Error::Sequence); }
        if event.ns < self.started { return Err(Error::ClockRegression); }
        match (self.state, event.edge) {
            (State::Waiting, Edge::Wake(outcome)) => {
                self.state = State::Woken(outcome, event.ns);
                self.next = 2;
                Ok(None)
            }
            (State::Woken(outcome, at), Edge::Dispatch(_) | Edge::RetireWithoutDispatch) => {
                let delta = event.ns.checked_sub(at).ok_or(Error::ClockRegression)?;
                let (ready_queue_ns, cleanup_queue_ns) = match event.edge {
                    Edge::Dispatch(DispatchKind::GuestReady) if outcome == Outcome::Ready => (Some(delta), None),
                    Edge::Dispatch(DispatchKind::GuestReady) => return Err(Error::Transition),
                    // READY may also be superseded by independently authenticated stop
                    // at dispatch; this projection does not authenticate that decision.
                    Edge::Dispatch(DispatchKind::Cleanup) => (None, Some(delta)),
                    Edge::RetireWithoutDispatch => (None, None),
                    _ => return Err(Error::Transition),
                };
                self.state = State::Finished;
                Ok(Some(Timing { raw_reason: self.raw_reason, outcome,
                    wait_ns: at - self.started, ready_queue_ns, cleanup_queue_ns }))
            }
            _ => Err(Error::Transition),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: Identity = Identity { execution: 1, generation: 2, domain: 3, ticket: 4, clock: [5;32] };
    fn event(sequence: u64, ns: u64, edge: Edge) -> Event { Event { identity: ID, sequence, ns, edge } }
    #[test]
    fn separates_wait_from_ready_queue() {
        let mut w = Wait::begin(ID, 3, 10).unwrap();
        assert_eq!(w.accept(event(1, 30, Edge::Wake(Outcome::Ready))), Ok(None));
        assert_eq!(w.accept(event(2, 37, Edge::Dispatch(DispatchKind::GuestReady))), Ok(Some(Timing {
            raw_reason: 3, outcome: Outcome::Ready, wait_ns: 20, ready_queue_ns: Some(7), cleanup_queue_ns: None
        })));
        assert_eq!(w.accept(event(2, 37, Edge::Dispatch(DispatchKind::GuestReady))), Err(Error::Finished));
    }
    #[test]
    fn cancellation_without_dispatch_preserves_unknown_reason() {
        let mut w = Wait::begin(ID, 65536, 10).unwrap();
        assert_eq!(w.accept(event(1, 10, Edge::Wake(Outcome::Cancelled))), Ok(None));
        assert_eq!(w.accept(event(2, 50, Edge::RetireWithoutDispatch)), Ok(Some(Timing {
            raw_reason: 65536, outcome: Outcome::Cancelled, wait_ns: 0, ready_queue_ns: None, cleanup_queue_ns: None
        })));
    }
    #[test]
    fn cleanup_is_not_ready_guest_dispatch() {
        for outcome in [Outcome::Ready, Outcome::Cancelled, Outcome::Failed] {
            let mut w = Wait::begin(ID, 3, 10).unwrap();
            assert_eq!(w.accept(event(1, 30, Edge::Wake(outcome))), Ok(None));
            assert_eq!(w.accept(event(2, 37, Edge::Dispatch(DispatchKind::Cleanup))), Ok(Some(Timing {
                raw_reason: 3, outcome, wait_ns: 20, ready_queue_ns: None, cleanup_queue_ns: Some(7)
            })));
        }
        for outcome in [Outcome::Cancelled, Outcome::Failed] {
            let mut w = Wait::begin(ID, 3, 10).unwrap();
            assert_eq!(w.accept(event(1, 30, Edge::Wake(outcome))), Ok(None));
            assert_eq!(w.accept(event(2, 37, Edge::Dispatch(DispatchKind::GuestReady))), Err(Error::Transition));
            assert_eq!(w.accept(event(2, 37, Edge::Dispatch(DispatchKind::Cleanup))), Err(Error::Invalid));
        }
    }
    #[test]
    fn invalidates_on_stale_identity_duplicate_gap_clock_and_loss() {
        for edge in [Edge::Dispatch(DispatchKind::GuestReady), Edge::Dispatch(DispatchKind::Cleanup), Edge::RetireWithoutDispatch] {
            let mut w = Wait::begin(ID, 1, 0).unwrap();
            assert_eq!(w.accept(event(1, 0, edge)), Err(Error::Transition));
        }
        for (bad, expected) in [
            (Event { identity: Identity { generation: 3, ..ID }, ..event(1, 10, Edge::Wake(Outcome::Ready)) }, Error::Identity),
            (event(2, 10, Edge::Wake(Outcome::Ready)), Error::Sequence),
            (event(1, 9, Edge::Wake(Outcome::Ready)), Error::ClockRegression),
        ] {
            let mut w = Wait::begin(ID, 1, 10).unwrap();
            assert_eq!(w.accept(bad), Err(expected));
            assert_eq!(w.accept(event(1, 10, Edge::Wake(Outcome::Ready))), Err(Error::Invalid));
        }
        let mut w = Wait::begin(ID, 1, 10).unwrap();
        assert_eq!(w.accept(event(1, 20, Edge::Wake(Outcome::Failed))), Ok(None));
        assert_eq!(w.accept(event(2, 19, Edge::Dispatch(DispatchKind::GuestReady))), Err(Error::ClockRegression));
        let mut w = Wait::begin(ID, 1, 10).unwrap();
        assert_eq!(w.accept(event(1, 20, Edge::Wake(Outcome::Ready))), Ok(None));
        assert_eq!(w.accept(event(2, 21, Edge::Wake(Outcome::Ready))), Err(Error::Transition));
        let mut w = Wait::begin(ID, 1, 10).unwrap();
        assert_eq!(w.mark_loss(), Err(Error::Loss));
        assert_eq!(w.accept(event(1, 20, Edge::Wake(Outcome::Ready))), Err(Error::Invalid));
        for raw in [0, 9, 10] { assert!(matches!(Wait::begin(ID, raw, 0), Err(Error::Reason))); }
    }
}
