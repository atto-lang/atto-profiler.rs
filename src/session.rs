//! Bounded session admission and exclusive CPU cost aggregation.
//! The caller must independently authenticate digests and sample provenance.
use crate::evidence::{BuildIdentity, RunId};
use crate::Scope;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub build: BuildIdentity,
    pub session: RunId,
    pub producer: RunId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeightUnit {
    Samples,
    CpuNanoseconds,
    Cycles,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdmissionError {
    IdentityMismatch,
    UnitMismatch,
    SequenceMismatch,
    ZeroWeight,
    Overflow,
    Invalidated,
    MissingIdentity,
    TerminalMismatch,
    Sealed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Sample {
    pub identity: Identity,
    pub sequence: u64,
    pub unit: WeightUnit,
    pub scope: Scope,
    pub weight: u64,
}

/// Declared terminal receipt, not a cryptographic attestation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Terminal {
    pub identity: Identity,
    pub unit: WeightUnit,
    pub next_sequence: u64,
    pub lost_observations: u64,
    pub observed_weight: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Completion {
    Open,
    Empty,
    CompleteDeclared,
    Partial,
    Invalid,
}

/// One ordered producer stream starting at sequence zero. Gaps are invalid
/// until explicitly declared. Not a wire decoder or multi-producer collector.
#[derive(Debug)]
pub struct Session {
    identity: Identity,
    unit: WeightUnit,
    next: u64,
    weights: [u64; 8],
    total: u64,
    lost: u64,
    invalid: bool,
    sealed: bool,
}

impl Session {
    pub fn new(identity: Identity, unit: WeightUnit) -> Result<Self, AdmissionError> {
        if !identity.build.valid() || identity.session == [0; 16] || identity.producer == [0; 16] {
            return Err(AdmissionError::MissingIdentity);
        }
        Ok(Self {
            identity,
            unit,
            next: 0,
            weights: [0; 8],
            total: 0,
            lost: 0,
            invalid: false,
            sealed: false,
        })
    }

    pub fn record(&mut self, sample: Sample) -> Result<(), AdmissionError> {
        if self.invalid {
            return Err(AdmissionError::Invalidated);
        }
        if self.sealed {
            return Err(AdmissionError::Sealed);
        }
        let result = self.record_inner(sample);
        if result.is_err() {
            self.invalid = true;
        }
        result
    }

    fn record_inner(&mut self, sample: Sample) -> Result<(), AdmissionError> {
        if sample.identity != self.identity {
            return Err(AdmissionError::IdentityMismatch);
        }
        if sample.unit != self.unit {
            return Err(AdmissionError::UnitMismatch);
        }
        if sample.sequence != self.next {
            return Err(AdmissionError::SequenceMismatch);
        }
        if sample.weight == 0 {
            return Err(AdmissionError::ZeroWeight);
        }
        let slot = slot(sample.scope);
        let next = self.next.checked_add(1).ok_or(AdmissionError::Overflow)?;
        let total = self
            .total
            .checked_add(sample.weight)
            .ok_or(AdmissionError::Overflow)?;
        let weight = self.weights[slot]
            .checked_add(sample.weight)
            .ok_or(AdmissionError::Overflow)?;
        self.next = next;
        self.total = total;
        self.weights[slot] = weight;
        Ok(())
    }

    /// Declare a contiguous gap starting at the next expected sequence.
    /// Lost observations have unknown weights and are never imputed.
    pub fn declare_loss(&mut self, count: u64) -> Result<(), AdmissionError> {
        if self.invalid {
            return Err(AdmissionError::Invalidated);
        }
        if self.sealed {
            return Err(AdmissionError::Sealed);
        }
        match (self.next.checked_add(count), self.lost.checked_add(count)) {
            (Some(next), Some(lost)) => {
                self.next = next;
                self.lost = lost;
                Ok(())
            }
            _ => {
                self.invalid = true;
                Err(AdmissionError::Overflow)
            }
        }
    }

    /// Seal the stream using externally authenticated terminal evidence.
    /// Equality checks alone do not authenticate the receipt or prove capture.
    pub fn seal(&mut self, terminal: Terminal) -> Result<Completion, AdmissionError> {
        if self.invalid {
            return Err(AdmissionError::Invalidated);
        }
        if self.sealed {
            return Err(AdmissionError::Sealed);
        }
        if terminal.identity != self.identity
            || terminal.unit != self.unit
            || terminal.next_sequence != self.next
            || terminal.lost_observations != self.lost
            || terminal.observed_weight != self.total
        {
            self.invalid = true;
            return Err(AdmissionError::TerminalMismatch);
        }
        self.sealed = true;
        Ok(self.completion())
    }

    pub const fn completion(&self) -> Completion {
        if self.invalid {
            Completion::Invalid
        } else if !self.sealed {
            Completion::Open
        } else if self.lost != 0 {
            Completion::Partial
        } else if self.next == 0 {
            Completion::Empty
        } else {
            Completion::CompleteDeclared
        }
    }

    pub const fn observed_weight(&self) -> u64 {
        self.total
    }

    pub const fn weight(&self, scope: Scope) -> u64 {
        self.weights[slot(scope)]
    }

    pub const fn unit(&self) -> WeightUnit {
        self.unit
    }

    pub const fn lost_observations(&self) -> u64 {
        self.lost
    }

    /// Validity of the admitted prefix, not proof of capture completeness.
    /// A separately verified terminal receipt is still required.
    pub const fn gap_free_prefix(&self) -> bool {
        !self.invalid && self.lost == 0
    }

    pub const fn invalidated(&self) -> bool {
        self.invalid
    }
}

const fn slot(scope: Scope) -> usize {
    match scope {
        Scope::Guest => 0,
        Scope::Core => 1,
        Scope::Alloc => 2,
        Scope::Std => 3,
        Scope::Runtime => 4,
        Scope::Host => 5,
        Scope::Kernel => 6,
        Scope::Unknown => 7,
    }
}
