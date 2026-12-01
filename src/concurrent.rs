//! Append-only bounded multi-producer recorder. Requires native atomic support.
//! Publication order is reservation order, not a global timestamp order.
use crate::abi::{Record, SIZE};
use crate::recorder_atomics::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

struct Slot {
    words: [AtomicU64; 8],
    published: AtomicBool,
}
impl Slot {
    fn new() -> Self {
        Self {
            words: core::array::from_fn(|_| AtomicU64::new(0)),
            published: AtomicBool::new(false),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushError {
    Invalid,
    Full,
    Contended,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotError {
    OutputTooSmall,
    Unpublished,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub count: usize,
    /// Sticky indicator, not a count of lost events.
    pub loss: bool,
}

pub struct ConcurrentRecorder<const N: usize> {
    stream: u64,
    next: AtomicUsize,
    loss: AtomicBool,
    slots: [Slot; N],
}

impl<const N: usize> ConcurrentRecorder<N> {
    pub fn new(stream: u64) -> Result<Self, PushError> {
        if stream == 0 {
            return Err(PushError::Invalid);
        }
        Ok(Self {
            stream,
            next: AtomicUsize::new(0),
            loss: AtomicBool::new(false),
            slots: core::array::from_fn(|_| Slot::new()),
        })
    }

    fn reject(&self, error: PushError) -> Result<usize, PushError> {
        self.loss.store(true, Ordering::Relaxed);
        Err(error)
    }

    /// Single reservation CAS attempt; never retry or overwrite.
    /// On contention or full capacity, loss is explicit. Caller sequence
    /// is replaced by the reservation ordinal. All writers must quiesce
    /// before export; no concurrent consumer or slot reuse is supported.
    pub fn try_record(&self, mut r: Record) -> Result<usize, PushError> {
        if r.stream != self.stream {
            return self.reject(PushError::Invalid);
        }
        let n = self.next.load(Ordering::Relaxed);
        if n >= N {
            return self.reject(PushError::Full);
        }
        r.sequence = n as u64;
        let bytes = match r.encode() {
            Ok(bytes) => bytes,
            Err(_) => return self.reject(PushError::Invalid),
        };
        if self.next.compare_exchange(n, n + 1, Ordering::Relaxed, Ordering::Relaxed).is_err() {
            return self.reject(PushError::Contended);
        }
        let slot = &self.slots[n];
        for (word, chunk) in slot.words.iter().zip(bytes.chunks_exact(8)) {
            let mut b = [0; 8];
            b.copy_from_slice(chunk);
            word.store(u64::from_le_bytes(b), Ordering::Relaxed);
        }
        slot.published.store(true, Ordering::Release);
        Ok(n)
    }

    /// Exclusive borrow prevents safe Rust producers from being active.
    /// No snapshot is returned for an unpublished reservation.
    pub fn snapshot(&mut self, out: &mut [[u8; SIZE]]) -> Result<Snapshot, SnapshotError> {
        let count = self.next.load(Ordering::Relaxed);
        if out.len() < count {
            return Err(SnapshotError::OutputTooSmall);
        }
        if self.slots[..count].iter().any(|s| !s.published.load(Ordering::Acquire)) {
            return Err(SnapshotError::Unpublished);
        }
        for (slot, dst) in self.slots[..count].iter().zip(out.iter_mut()) {
            for (word, chunk) in slot.words.iter().zip(dst.chunks_exact_mut(8)) {
                chunk.copy_from_slice(&word.load(Ordering::Relaxed).to_le_bytes());
            }
        }
        Ok(Snapshot { count, loss: self.loss.load(Ordering::Relaxed) })
    }
}
