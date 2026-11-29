//! Single-stream, bounded lifetime ledger. Not a global allocator hook.
use crate::abi::{Kind, Record};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Invalid,
    Sequence,
    Stream,
    Clock,
    Capacity,
    Stale,
    Live,
    Unknown,
    Overflow,
    Incomplete,
}

#[derive(Clone, Copy)]
struct Slot {
    generation: u64,
    live: Option<u64>,
}

pub struct Ledger {
    stream: u64,
    next: u64,
    time: u64,
    capacity: usize,
    slots: BTreeMap<u64, Slot>,
    live: u64,
    peak: u64,
    valid: bool,
}

impl Ledger {
    pub fn new(stream: u64, capacity: usize) -> Result<Self, Error> {
        if stream == 0 || capacity > 1_000_000 {
            return Err(Error::Invalid);
        }
        Ok(Self { stream, next: 0, time: 0, capacity, slots: BTreeMap::new(),
            live: 0, peak: 0, valid: true })
    }

    pub fn apply(&mut self, r: Record) -> Result<(), Error> {
        if !self.valid {
            return Err(Error::Incomplete);
        }
        let result = self.apply_inner(r);
        if result.is_err() {
            self.valid = false;
        }
        result
    }

    fn apply_inner(&mut self, r: Record) -> Result<(), Error> {
        r.validate().map_err(|_| Error::Invalid)?;
        if r.stream != self.stream { return Err(Error::Stream); }
        if r.sequence != self.next { return Err(Error::Sequence); }
        if r.timestamp < self.time { return Err(Error::Clock); }
        let next = self.next.checked_add(1).ok_or(Error::Overflow)?;
        match r.kind {
            Kind::Allocation => {
                if let Some(old) = self.slots.get(&r.identity) {
                    if old.live.is_some() { return Err(Error::Live); }
                    if r.generation <= old.generation { return Err(Error::Stale); }
                } else if self.slots.len() == self.capacity {
                    return Err(Error::Capacity);
                }
                let live = self.live.checked_add(r.value).ok_or(Error::Overflow)?;
                self.slots.insert(r.identity, Slot { generation: r.generation, live: Some(r.value) });
                self.live = live;
                self.peak = self.peak.max(live);
            }
            Kind::Free => {
                let old = self.slots.get_mut(&r.identity).ok_or(Error::Unknown)?;
                if old.generation != r.generation { return Err(Error::Stale); }
                let bytes = old.live.ok_or(Error::Unknown)?;
                let live = self.live.checked_sub(bytes).ok_or(Error::Overflow)?;
                old.live = None;
                self.live = live;
            }
            _ => {}
        }
        self.next = next;
        self.time = r.timestamp;
        Ok(())
    }

    /// Caller must provide the independently observed terminal sequence and loss.
    /// Exact only for a stream starting with an empty allocation inventory.
    pub fn finish(&self, terminal_next: u64, dropped: u64) -> Result<(u64,u64), Error> {
        if !self.valid || dropped != 0 || terminal_next != self.next {
            return Err(Error::Incomplete);
        }
        Ok((self.live,self.peak))
    }
}
