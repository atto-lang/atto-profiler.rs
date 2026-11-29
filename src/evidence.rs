//! In-memory declared evidence validation; not a wire codec or attestation.
use crate::{TestMode, TestOutcome};

pub type Digest = [u8; 32];
pub type RunId = [u8; 16];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BuildIdentity {
    pub source_tree: Digest,
    pub compiler: Digest,
    pub configuration: Digest,
    pub artifact: Digest,
    pub semantic_manifest: Digest,
    pub profile_map: Digest,
    pub target: Digest,
}

impl BuildIdentity {
    pub(crate) fn valid(&self) -> bool {
        [
            self.source_tree,
            self.compiler,
            self.configuration,
            self.artifact,
            self.semantic_manifest,
            self.profile_map,
            self.target,
        ]
        .iter()
        .all(|d| *d != [0; 32])
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Instrumentation {
    Sampling,
    ProfileProbes,
    Fuzz,
    Race,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Session {
    pub build: BuildIdentity,
    pub run: RunId,
    pub workload: Digest,
    pub environment: Digest,
    pub collector: Digest,
    pub measurement_policy: Digest,
    pub instrumentation: Instrumentation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvidenceError {
    MissingIdentity,
    BuildMismatch,
    RunMismatch,
    ModeMismatch,
    MissingObservation,
    ContradictoryOutcome,
    Incomparable,
}

impl Session {
    pub fn validate(&self) -> Result<(), EvidenceError> {
        if !self.build.valid()
            || self.run == [0; 16]
            || [
                self.workload,
                self.environment,
                self.collector,
                self.measurement_policy,
            ]
            .contains(&[0; 32])
        {
            return Err(EvidenceError::MissingIdentity);
        }
        Ok(())
    }

    /// Candidate and baseline may differ in source, artifact, and semantic map.
    /// Matching declared environment/policy is necessary, not sufficient for
    /// a statistically valid performance comparison.
    pub fn comparable_to(&self, baseline: &Self) -> Result<(), EvidenceError> {
        self.validate()?;
        baseline.validate()?;
        if self.run == baseline.run
            || self.workload != baseline.workload
            || self.environment != baseline.environment
            || self.collector != baseline.collector
            || self.measurement_policy != baseline.measurement_policy
            || self.build.compiler != baseline.build.compiler
            || self.build.configuration != baseline.build.configuration
            || self.build.target != baseline.build.target
            || self.instrumentation != baseline.instrumentation
            || matches!(self.instrumentation, Instrumentation::Fuzz | Instrumentation::Race)
        {
            return Err(EvidenceError::Incomparable);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Observation {
    None,
    Normal { completed_cases: u64 },
    Fuzz {
        generator: Digest,
        corpus: Digest,
        seed: u64,
        completed_cases: u64,
    },
    Race {
        detector: Digest,
        schedule: Digest,
        observed_accesses: u64,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub build: BuildIdentity,
    pub run: RunId,
    pub mode: TestMode,
    pub outcome: TestOutcome,
    pub observation: Observation,
    pub complete: bool,
    pub dropped: u64,
    pub finding: Option<Digest>,
}

impl Receipt {
    /// Checks internal consistency and declared identity. Does not establish
    /// detector correctness, replayability, provenance or race freedom.
    pub fn validate_for(&self, session: &Session) -> Result<(), EvidenceError> {
        session.validate()?;
        if self.build != session.build {
            return Err(EvidenceError::BuildMismatch);
        }
        if self.run != session.run {
            return Err(EvidenceError::RunMismatch);
        }
        if !matches!(
            (self.mode, session.instrumentation),
            (TestMode::Normal, Instrumentation::Sampling | Instrumentation::ProfileProbes)
                | (TestMode::Fuzz, Instrumentation::Fuzz)
                | (TestMode::Race, Instrumentation::Race)
        ) {
            return Err(EvidenceError::ModeMismatch);
        }
        if matches!(self.outcome, TestOutcome::NotExecuted | TestOutcome::Unsupported) {
            if self.observation != Observation::None
                || self.complete
                || self.dropped != 0
                || self.finding.is_some()
            {
                return Err(EvidenceError::ContradictoryOutcome);
            }
            return Ok(());
        }
        let count = match (self.mode, self.observation) {
            (_, Observation::None) if self.outcome == TestOutcome::Inconclusive => 0,
            (TestMode::Normal, Observation::Normal { completed_cases }) => completed_cases,
            (TestMode::Fuzz, Observation::Fuzz { generator, corpus, completed_cases, .. })
                if generator != [0; 32] && corpus != [0; 32] => completed_cases,
            (TestMode::Race, Observation::Race { detector, schedule, observed_accesses })
                if detector != [0; 32] && schedule != [0; 32] => observed_accesses,
            _ => return Err(EvidenceError::MissingObservation),
        };
        match self.outcome {
            TestOutcome::FindingObserved => {
                // A crash can occur before any case completes.
                if self.finding.is_none() || self.finding == Some([0; 32]) {
                    return Err(EvidenceError::MissingObservation);
                }
            }
            TestOutcome::NoFindingObserved => {
                if !self.complete || self.dropped != 0 || count == 0 || self.finding.is_some() {
                    return Err(EvidenceError::ContradictoryOutcome);
                }
            }
            TestOutcome::Inconclusive => {
                if self.finding.is_some() {
                    return Err(EvidenceError::ContradictoryOutcome);
                }
            }
            _ => return Err(EvidenceError::ContradictoryOutcome),
        }
        Ok(())
    }
}
