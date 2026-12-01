//! Caller-owned bounded ABI buffer. No heap or clock is used by this module.
//! No concurrent use, slot recycling, runtime integration or authentication.
use crate::abi::{Record, SIZE};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { InvalidBinding, Capacity }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome { Disabled, Full, Invalid, Recorded }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub enabled: bool,
    pub stream: u64,
    pub recorded: usize,
    pub lost: u64,
}
impl Receipt {
    /// Nonempty lossless declared prefix; not a complete-run attestation.
    pub fn nonempty_lossless(&self) -> bool {
        self.enabled && self.recorded != 0 && self.lost == 0
    }
}
pub struct Capture<'a> {
    slots: &'a mut [[u8; SIZE]],
    len: usize,
    lost: u64,
    enabled: bool,
    stream: u64,
}
impl<'a> Capture<'a> {
    pub fn new(slots: &'a mut [[u8; SIZE]], stream: u64, enabled: bool) -> Result<Self, Error> {
        if stream == 0 { return Err(Error::InvalidBinding); }
        if slots.len() > 65536 { return Err(Error::Capacity); }
        Ok(Self { slots, len: 0, lost: 0, enabled, stream })
    }

    fn reject(&mut self, outcome: Outcome) -> Outcome {
        self.lost = self.lost.saturating_add(1);
        outcome
    }

    /// Disabled and full paths never invoke the event factory. The factory
    /// itself is caller-owned: compiler must prove no alloc, panic, suspension,
    /// I/O or other effects if it is used in a guest hot path. It must not
    /// allocate in its construction or destructor either.
    /// The caller supplies the stream; sequence is assigned by this capture,
    /// not an external producer sequence. Loss must accompany every export.
    pub fn try_record<F: FnOnce() -> Record>(&mut self, make: F) -> Outcome {
        if !self.enabled { return Outcome::Disabled; }
        if self.len == self.slots.len() { return self.reject(Outcome::Full); }
        let mut record = make();
        if record.stream != self.stream { return self.reject(Outcome::Invalid); }
        record.sequence = self.len as u64;
        let bytes = match record.encode() {
            Ok(bytes) => bytes,
            Err(_) => return self.reject(Outcome::Invalid),
        };
        self.slots[self.len] = bytes;
        self.len += 1;
        Outcome::Recorded
    }

    /// Consume the writer; no caller can record through it after export.
    /// Only initialized prefix is exposed, not unused caller storage.
    pub fn finish(self) -> (Receipt, &'a [[u8; SIZE]]) {
        let receipt = Receipt { enabled: self.enabled, stream: self.stream,
            recorded: self.len, lost: self.lost };
        (receipt, &self.slots[..self.len])
    }
}
