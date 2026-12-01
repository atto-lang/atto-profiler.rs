//! Host-side reference accounting for a single complete, ordered stream
//! starting with an empty allocation inventory.
use crate::{Event, Scope};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    DuplicateAllocation,
    UnknownFree,
    Overflow,
    InvalidStream,
}

#[derive(Debug)]
pub struct Accounting {
    live: BTreeMap<u64, (u64, u64)>,
    samples: BTreeMap<(Scope, u64), u64>,
    live_bytes: u64,
    peak_bytes: u64,
    allocated_bytes: u64,
    valid: bool,
}

impl Default for Accounting {
    fn default() -> Self {
        Self::new()
    }
}

impl Accounting {
    pub fn new() -> Self {
        Self {
            live: BTreeMap::new(),
            samples: BTreeMap::new(),
            live_bytes: 0,
            peak_bytes: 0,
            allocated_bytes: 0,
            valid: true,
        }
    }

    pub fn apply(&mut self, event: Event) -> Result<(), Error> {
        if !self.valid {
            return Err(Error::InvalidStream);
        }
        let result = self.apply_inner(event);
        if result.is_err() {
            self.valid = false;
        }
        result
    }

    fn apply_inner(&mut self, event: Event) -> Result<(), Error> {
        match event {
            Event::CpuSample { scope, site } => {
                let n = self.samples.entry((scope, site)).or_default();
                *n = n.checked_add(1).ok_or(Error::Overflow)?;
            }
            Event::Alloc { id, bytes, site } => {
                if self.live.contains_key(&id) {
                    return Err(Error::DuplicateAllocation);
                }
                let live = self.live_bytes.checked_add(bytes).ok_or(Error::Overflow)?;
                let total = self.allocated_bytes.checked_add(bytes).ok_or(Error::Overflow)?;
                self.live.insert(id, (bytes, site));
                self.live_bytes = live;
                self.allocated_bytes = total;
                self.peak_bytes = self.peak_bytes.max(live);
            }
            Event::Free { id } => {
                let (bytes, _) = self.live.get(&id).copied().ok_or(Error::UnknownFree)?;
                let live = self.live_bytes.checked_sub(bytes).ok_or(Error::Overflow)?;
                self.live.remove(&id);
                self.live_bytes = live;
            }
        }
        Ok(())
    }

    pub fn mark_loss(&mut self, dropped: u64) {
        if dropped != 0 {
            self.valid = false;
        }
    }

    /// Exact only if the caller independently establishes a complete stream
    /// with an empty starting inventory. This is not a process RSS metric.
    pub fn allocation_totals(&self) -> Option<(u64, u64, u64)> {
        self.valid.then_some((self.live_bytes, self.peak_bytes, self.allocated_bytes))
    }

    /// Observed sample counts, not nanoseconds or exact CPU utilization.
    pub fn observed_samples(&self, scope: Scope, site: u64) -> u64 {
        self.samples.get(&(scope, site)).copied().unwrap_or(0)
    }

    pub fn stream_valid(&self) -> bool {
        self.valid
    }
}
