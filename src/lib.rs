#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

//! Reference recording and accounting primitives, not a runtime ABI.

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Scope {
    Guest,
    Core,
    Alloc,
    Std,
    Runtime,
    Host,
    Kernel,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    CpuSample { scope: Scope, site: u64 },
    Alloc { id: u64, bytes: u64, site: u64 },
    Free { id: u64 },
}

/// Single-owner, fixed-capacity buffer. No concurrent access contract.
/// Once full, it retains the prefix and records dropped events.
pub struct Recorder<const N: usize> {
    events: [Option<Event>; N],
    len: usize,
    dropped: u64,
}

impl<const N: usize> Default for Recorder<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Recorder<N> {
    pub const fn new() -> Self {
        Self {
            events: [None; N],
            len: 0,
            dropped: 0,
        }
    }

    pub fn record(&mut self, event: Event) -> bool {
        if self.len == N {
            self.dropped = self.dropped.saturating_add(1);
            return false;
        }
        self.events[self.len] = Some(event);
        self.len += 1;
        true
    }

    pub fn events(&self) -> impl Iterator<Item = Event> + '_ {
        self.events[..self.len].iter().copied().flatten()
    }

    pub const fn dropped(&self) -> u64 {
        self.dropped
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capability {
    Unsupported,
    Unmeasured,
    Sampled,
    Instrumented,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TestMode {
    Normal,
    Fuzz,
    Race,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TestOutcome {
    NotExecuted,
    Unsupported,
    Inconclusive,
    NoFindingObserved,
    FindingObserved,
}

/// A seed or schedule ID is not itself proof of replayability.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TestReceipt {
    pub mode: TestMode,
    pub outcome: TestOutcome,
    pub build: [u8; 32],
    pub run_id: [u8; 16],
}

#[cfg(feature = "std")]
pub mod accounting;

pub mod evidence;

#[cfg(feature = "std")]
pub mod symbolizer;
#[cfg(feature = "std")]
pub mod guest;
#[cfg(feature = "std")]
pub mod analysis;

pub mod abi;
#[cfg(feature = "std")]
pub mod lifecycle;

#[cfg(all(target_has_atomic = "64", target_has_atomic = "ptr", target_has_atomic = "8"))]
mod recorder_atomics {
    pub(crate) use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
}

#[cfg(all(target_has_atomic = "64", target_has_atomic = "ptr", target_has_atomic = "8"))]
pub mod concurrent;

#[cfg(feature = "std")]
pub mod linux_proc;

#[cfg(feature = "std")]
pub mod retained;

#[cfg(feature = "std")]
pub mod perf_adapter;

pub mod session;

#[cfg(feature = "std")]
pub mod actor_latency;

pub mod span_clock;

pub mod call_counts;

pub mod owner_capture;

pub mod suspension_timing;

#[cfg(feature = "std")]
pub mod critical_path;

#[cfg(feature = "std")]
pub mod trace;
