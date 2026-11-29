use atto_profiler::session::{AdmissionError, Completion, Identity, Sample, Session, Terminal, WeightUnit};
use atto_profiler::evidence::BuildIdentity;
use atto_profiler::Scope;

const ID: Identity = Identity {
    build: BuildIdentity {
        source_tree: [1; 32],
        compiler: [2; 32],
        configuration: [3; 32],
        artifact: [4; 32],
        semantic_manifest: [5; 32],
        profile_map: [6; 32],
        target: [7; 32],
    },
    session: [3; 16],
    producer: [4; 16],
};

fn sample(sequence: u64, scope: Scope, weight: u64) -> Sample {
    Sample {
        identity: ID,
        sequence,
        unit: WeightUnit::Samples,
        scope,
        weight,
    }
}

#[test]
fn exclusive_cost_conservation() {
    let mut session = Session::new(ID, WeightUnit::Samples).unwrap();
    let scopes = [
        Scope::Guest,
        Scope::Core,
        Scope::Alloc,
        Scope::Std,
        Scope::Runtime,
        Scope::Host,
        Scope::Kernel,
        Scope::Unknown,
    ];
    for (i, scope) in scopes.iter().copied().enumerate() {
        session.record(sample(i as u64, scope, 2)).unwrap();
    }
    assert_eq!(session.observed_weight(), 16);
    assert_eq!(
        scopes.iter().map(|s| session.weight(*s)).sum::<u64>(),
        16
    );
    assert!(session.gap_free_prefix());
}

#[test]
fn wrong_identity_invalidates_without_mutating_weight() {
    for field in 0..9 {
        let mut session = Session::new(ID, WeightUnit::Samples).unwrap();
        let mut s = sample(0, Scope::Guest, 1);
        match field {
            0 => s.identity.build.artifact[0] ^= 1,
            1 => s.identity.build.profile_map[0] ^= 1,
            2 => s.identity.build.source_tree[0] ^= 1,
            3 => s.identity.build.compiler[0] ^= 1,
            4 => s.identity.build.configuration[0] ^= 1,
            5 => s.identity.build.semantic_manifest[0] ^= 1,
            6 => s.identity.build.target[0] ^= 1,
            7 => s.identity.session[0] ^= 1,
            _ => s.identity.producer[0] ^= 1,
        }
        assert_eq!(session.record(s), Err(AdmissionError::IdentityMismatch));
        assert_eq!(session.observed_weight(), 0);
        assert_eq!(
            session.record(sample(0, Scope::Guest, 1)),
            Err(AdmissionError::Invalidated)
        );
    }
}

#[test]
fn incompatible_units_are_rejected() {
    let mut session = Session::new(ID, WeightUnit::Cycles).unwrap();
    assert_eq!(
        session.record(sample(0, Scope::Guest, 1)),
        Err(AdmissionError::UnitMismatch)
    );
    assert!(session.invalidated());
}

#[test]
fn gap_explicitly_marks_incomplete_evidence() {
    let mut session = Session::new(ID, WeightUnit::Samples).unwrap();
    session.record(sample(0, Scope::Guest, 3)).unwrap();
    session.declare_loss(2).unwrap();
    session.record(sample(3, Scope::Std, 1)).unwrap();
    assert_eq!(session.lost_observations(), 2);
    assert_eq!(session.observed_weight(), 4);
    assert!(!session.gap_free_prefix());
    assert!(!session.invalidated());
}

#[test]
fn duplicate_or_unannounced_gap_is_rejected() {
    for sequence in [0, 2] {
        let mut session = Session::new(ID, WeightUnit::Samples).unwrap();
        session.record(sample(0, Scope::Guest, 1)).unwrap();
        assert_eq!(
            session.record(sample(sequence, Scope::Std, 1)),
            Err(AdmissionError::SequenceMismatch)
        );
        assert_eq!(session.weight(Scope::Std), 0);
        assert!(!session.gap_free_prefix());
    }
}

#[test]
fn arithmetic_failure_is_sticky_and_transactional() {
    let mut session = Session::new(ID, WeightUnit::Samples).unwrap();
    session.record(sample(0, Scope::Guest, u64::MAX)).unwrap();
    assert_eq!(
        session.record(sample(1, Scope::Std, 1)),
        Err(AdmissionError::Overflow)
    );
    assert_eq!(session.weight(Scope::Std), 0);
    assert_eq!(session.observed_weight(), u64::MAX);
    assert!(session.invalidated());
    let mut gap = Session::new(ID, WeightUnit::Samples).unwrap();
    gap.declare_loss(u64::MAX).unwrap();
    assert_eq!(gap.declare_loss(1), Err(AdmissionError::Overflow));
    assert!(gap.invalidated());
}

#[test]
fn zero_weight_is_rejected() {
    let mut session = Session::new(ID, WeightUnit::Samples).unwrap();
    assert_eq!(
        session.record(sample(0, Scope::Guest, 0)),
        Err(AdmissionError::ZeroWeight)
    );
    assert!(session.invalidated());
}

fn terminal(next: u64, lost: u64, weight: u64) -> Terminal {
    Terminal {
        identity: ID,
        unit: WeightUnit::Samples,
        next_sequence: next,
        lost_observations: lost,
        observed_weight: weight,
    }
}

#[test]
fn missing_identity_is_rejected_before_admission() {
    let mut id = ID;
    id.producer = [0; 16];
    assert!(matches!(
        Session::new(id, WeightUnit::Samples),
        Err(AdmissionError::MissingIdentity)
    ));
    id = ID;
    id.build.source_tree = [0; 32];
    assert!(matches!(
        Session::new(id, WeightUnit::Samples),
        Err(AdmissionError::MissingIdentity)
    ));
}

#[test]
fn terminal_receipt_does_not_promote_empty_or_lossy_capture() {
    let mut empty = Session::new(ID, WeightUnit::Samples).unwrap();
    assert_eq!(empty.completion(), Completion::Open);
    assert_eq!(empty.seal(terminal(0, 0, 0)), Ok(Completion::Empty));
    let mut partial = Session::new(ID, WeightUnit::Samples).unwrap();
    partial.declare_loss(1).unwrap();
    assert_eq!(partial.seal(terminal(1, 1, 0)), Ok(Completion::Partial));
    let mut full = Session::new(ID, WeightUnit::Samples).unwrap();
    full.record(sample(0, Scope::Core, 7)).unwrap();
    assert_eq!(full.seal(terminal(1, 0, 7)), Ok(Completion::CompleteDeclared));
    assert_eq!(full.record(sample(1, Scope::Core, 9)), Err(AdmissionError::Sealed));
    assert_eq!(full.declare_loss(1), Err(AdmissionError::Sealed));
    assert_eq!(full.seal(terminal(1, 0, 7)), Err(AdmissionError::Sealed));
    assert_eq!(full.observed_weight(), 7);
}

#[test]
fn terminal_mismatch_invalidates() {
    let mut stream = Session::new(ID, WeightUnit::Samples).unwrap();
    stream.record(sample(0, Scope::Guest, 1)).unwrap();
    assert_eq!(stream.seal(terminal(1, 0, 2)), Err(AdmissionError::TerminalMismatch));
    assert_eq!(stream.completion(), Completion::Invalid);
}

#[test]
fn exhaustive_small_stream_model() {
    // Independent sequence ledger: Some(weight) is a sample, None is loss.
    // Explore 6^5 traces including valid records, loss, mismatches and seal.
    for mut trace in 0..7776 {
        let mut stream = Session::new(ID, WeightUnit::Samples).unwrap();
        let mut ledger: Vec<Option<(Scope, u64)>> = Vec::new();
        let mut invalid = false;
        let mut sealed = false;
        for _ in 0..5 {
            let op = trace % 6;
            trace /= 6;
            let next = ledger.len() as u64;
            let lost = ledger.iter().filter(|x| x.is_none()).count() as u64;
            let weight = ledger.iter().flatten().map(|(_, w)| *w).sum();
            let accepted = !invalid && !sealed && op != 3 && op != 4;
            let result = match op {
                0 => stream.record(sample(next, Scope::Guest, 1)),
                1 => stream.record(sample(next, Scope::Core, 2)),
                2 => stream.declare_loss(1),
                3 => stream.record(sample(next + 1, Scope::Guest, 1)),
                4 => stream.record(sample(next, Scope::Guest, 0)),
                _ => stream.seal(terminal(next, lost, weight)).map(|_| ()),
            };
            assert_eq!(result.is_ok(), accepted);
            if accepted {
                match op {
                    0 => ledger.push(Some((Scope::Guest, 1))),
                    1 => ledger.push(Some((Scope::Core, 2))),
                    2 => ledger.push(None),
                    _ => sealed = true,
                }
            } else if !sealed {
                invalid = true;
            }
            let sum: u64 = ledger.iter().flatten().map(|(_, w)| *w).sum();
            assert_eq!(stream.observed_weight(), sum);
            for scope in [Scope::Guest, Scope::Core] {
                let expected: u64 = ledger.iter().flatten()
                    .filter(|(s, _)| *s == scope).map(|(_, w)| *w).sum();
                assert_eq!(stream.weight(scope), expected);
            }
            let lost = ledger.iter().filter(|x| x.is_none()).count() as u64;
            assert_eq!(stream.lost_observations(), lost);
            let expected = if invalid { Completion::Invalid }
                else if !sealed { Completion::Open }
                else if lost != 0 { Completion::Partial }
                else if ledger.is_empty() { Completion::Empty }
                else { Completion::CompleteDeclared };
            assert_eq!(stream.completion(), expected);
        }
    }
}
