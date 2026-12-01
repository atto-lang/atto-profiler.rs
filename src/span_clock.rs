//! Allocation-free host reference for logical span timing, not a guest hook.
//! Elapsed time in the active phase is not measured on-CPU time.
use crate::evidence::Digest;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub run: [u8; 16],
    pub execution: u64,
    pub generation: u64,
    pub invocation: u64,
    pub site: u32,
    pub clock: Digest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome { Return, Throw, Raise, Panic, Cancel, ActorStop }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge { Suspend, Resume, Finish(Outcome) }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub identity: Identity,
    pub sequence: u64,
    /// Explicitly normalized nanoseconds in the same calibrated clock domain.
    /// Zero is a valid observation, not a disabled/invalid sentinel.
    pub ns: u64,
    pub edge: Edge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Identity, Sequence, ClockRegression, Transition, Overflow, Loss, Invalid, Finished }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Completion {
    pub identity: Identity,
    pub outcome: Outcome,
    pub elapsed_ns: u64,
    pub active_elapsed_ns: u64,
    pub suspended_elapsed_ns: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State { Active, Suspended, Finished(Completion), Invalid }

/// Single logical span, one ordered producer, independently admitted start
/// (sequence zero). Does not authenticate IDs, enforce scheduler ownership,
/// capture time, or merge concurrent events. Missing evidence is invalid.
pub struct Span {
    identity: Identity,
    started: u64,
    last: u64,
    next: u64,
    active: u64,
    suspended: u64,
    state: State,
}
impl Span {
    pub fn begin(identity: Identity, ns: u64) -> Result<Self, Error> {
        if identity.run == [0; 16] || identity.execution == 0
            || identity.generation == 0 || identity.invocation == 0
            || identity.site == 0 || identity.site > i32::MAX as u32
            || identity.clock == [0; 32]
        {
            return Err(Error::Identity);
        }
        Ok(Self { identity, started: ns, last: ns, next: 1,
            active: 0, suspended: 0, state: State::Active })
    }

    /// Loss before sealing invalidates the span; a later transport-wide loss
    /// must separately invalidate the enclosing capture receipt.
    pub fn mark_loss(&mut self) -> Result<(), Error> {
        match self.state {
            State::Finished(_) => Err(Error::Finished),
            State::Invalid => Err(Error::Invalid),
            _ => { self.state = State::Invalid; Err(Error::Loss) }
        }
    }

    pub fn completion(&self) -> Option<Completion> {
        if let State::Finished(c) = self.state { Some(c) } else { None }
    }

    pub fn accept(&mut self, event: Event) -> Result<Option<Completion>, Error> {
        match self.state {
            State::Finished(_) => return Err(Error::Finished),
            State::Invalid => return Err(Error::Invalid),
            _ => {}
        }
        let result = self.advance(event);
        if result.is_err() { self.state = State::Invalid; }
        result
    }

    fn advance(&mut self, event: Event) -> Result<Option<Completion>, Error> {
        if event.identity != self.identity { return Err(Error::Identity); }
        if event.sequence != self.next { return Err(Error::Sequence); }
        let delta = event.ns.checked_sub(self.last).ok_or(Error::ClockRegression)?;
        let next = self.next.checked_add(1).ok_or(Error::Overflow)?;
        let (active, suspended) = match self.state {
            State::Active => (self.active.checked_add(delta).ok_or(Error::Overflow)?, self.suspended),
            State::Suspended => (self.active, self.suspended.checked_add(delta).ok_or(Error::Overflow)?),
            _ => return Err(Error::Invalid),
        };
        let state = match (self.state, event.edge) {
            (State::Active, Edge::Suspend) => State::Suspended,
            (State::Suspended, Edge::Resume) => State::Active,
            (State::Active, Edge::Finish(outcome))
            | (State::Suspended, Edge::Finish(outcome @ (Outcome::Cancel | Outcome::ActorStop))) => {
                let elapsed_ns = event.ns.checked_sub(self.started).ok_or(Error::ClockRegression)?;
                if active.checked_add(suspended) != Some(elapsed_ns) { return Err(Error::Overflow); }
                State::Finished(Completion { identity: self.identity, outcome,
                    elapsed_ns, active_elapsed_ns: active, suspended_elapsed_ns: suspended })
            }
            _ => return Err(Error::Transition),
        };
        self.last = event.ns;
        self.next = next;
        self.active = active;
        self.suspended = suspended;
        self.state = state;
        Ok(self.completion())
    }
}
