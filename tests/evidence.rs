use atto_profiler::evidence::*;
use atto_profiler::{TestMode, TestOutcome};

fn session() -> Session {
    Session {
        build: BuildIdentity {
            source_tree: [1; 32], compiler: [2; 32], configuration: [3; 32],
            artifact: [4; 32], semantic_manifest: [5; 32], profile_map: [6; 32],
            target: [7; 32],
        },
        run: [1; 16], workload: [8; 32], environment: [9; 32],
        collector: [10; 32], measurement_policy: [11; 32],
        instrumentation: Instrumentation::Fuzz,
    }
}

fn receipt(s: Session) -> Receipt {
    Receipt {
        build: s.build, run: s.run, mode: TestMode::Fuzz,
        outcome: TestOutcome::NoFindingObserved,
        observation: Observation::Fuzz {
            generator: [12; 32], corpus: [13; 32], seed: 0, completed_cases: 100,
        },
        complete: true, dropped: 0, finding: None,
    }
}

#[test]
fn matching_fuzz_receipt() {
    let s = session();
    assert_eq!(receipt(s).validate_for(&s), Ok(()));
}

#[test]
fn exact_build_and_run_required() {
    let s = session();
    let mut r = receipt(s);
    r.build.artifact = [99; 32];
    assert_eq!(r.validate_for(&s), Err(EvidenceError::BuildMismatch));
    r = receipt(s);
    r.run = [2; 16];
    assert_eq!(r.validate_for(&s), Err(EvidenceError::RunMismatch));
}

#[test]
fn lost_observations_cannot_report_clean_campaign() {
    let s = session();
    let mut r = receipt(s);
    r.dropped = 1;
    assert_eq!(r.validate_for(&s), Err(EvidenceError::ContradictoryOutcome));
    r.outcome = TestOutcome::FindingObserved;
    r.finding = Some([14; 32]);
    assert_eq!(r.validate_for(&s), Ok(()));
}

#[test]
fn race_requires_race_evidence() {
    let mut s = session();
    s.instrumentation = Instrumentation::Race;
    let mut r = receipt(s);
    assert_eq!(r.validate_for(&s), Err(EvidenceError::ModeMismatch));
    r.mode = TestMode::Race;
    assert_eq!(r.validate_for(&s), Err(EvidenceError::MissingObservation));
    r.observation = Observation::Race {
        detector: [21; 32], schedule: [22; 32], observed_accesses: 1,
    };
    assert_eq!(r.validate_for(&s), Ok(()));
}

#[test]
fn unsupported_is_not_execution() {
    let s = session();
    let mut r = receipt(s);
    r.outcome = TestOutcome::Unsupported;
    assert_eq!(r.validate_for(&s), Err(EvidenceError::ContradictoryOutcome));
    r.observation = Observation::None;
    r.complete = false;
    assert_eq!(r.validate_for(&s), Ok(()));
}

#[test]
fn comparison_rejects_correctness_instrumentation_and_mismatched_environment() {
    let mut a = session();
    let mut b = a;
    b.run = [2; 16];
    assert_eq!(a.comparable_to(&b), Err(EvidenceError::Incomparable));
    a.instrumentation = Instrumentation::Sampling;
    b.instrumentation = Instrumentation::Sampling;
    b.build.source_tree = [20; 32];
    b.build.artifact = [21; 32];
    assert_eq!(a.comparable_to(&b), Ok(()));
    b.environment = [99; 32];
    assert_eq!(a.comparable_to(&b), Err(EvidenceError::Incomparable));
}

#[test]
fn missing_identity_is_rejected() {
    let mut s = session();
    s.build.profile_map = [0; 32];
    assert_eq!(receipt(s).validate_for(&s), Err(EvidenceError::MissingIdentity));
}

#[test]
fn default_accounting_is_usable() {
    let a = atto_profiler::accounting::Accounting::default();
    assert_eq!(a.allocation_totals(), Some((0, 0, 0)));
}
