use atto_profiler::session::{AdmissionError, Identity, Sample, Session, WeightUnit};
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
    let mut session = Session::new(ID, WeightUnit::Samples);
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
        let mut session = Session::new(ID, WeightUnit::Samples);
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
    let mut session = Session::new(ID, WeightUnit::Cycles);
    assert_eq!(
        session.record(sample(0, Scope::Guest, 1)),
        Err(AdmissionError::UnitMismatch)
    );
    assert!(session.invalidated());
}

#[test]
fn gap_explicitly_marks_incomplete_evidence() {
    let mut session = Session::new(ID, WeightUnit::Samples);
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
        let mut session = Session::new(ID, WeightUnit::Samples);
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
    let mut session = Session::new(ID, WeightUnit::Samples);
    session.record(sample(0, Scope::Guest, u64::MAX)).unwrap();
    assert_eq!(
        session.record(sample(1, Scope::Std, 1)),
        Err(AdmissionError::Overflow)
    );
    assert_eq!(session.weight(Scope::Std), 0);
    assert_eq!(session.observed_weight(), u64::MAX);
    assert!(session.invalidated());
    let mut gap = Session::new(ID, WeightUnit::Samples);
    gap.declare_loss(u64::MAX).unwrap();
    assert_eq!(gap.declare_loss(1), Err(AdmissionError::Overflow));
    assert!(gap.invalidated());
}

#[test]
fn zero_weight_is_rejected() {
    let mut session = Session::new(ID, WeightUnit::Samples);
    assert_eq!(
        session.record(sample(0, Scope::Guest, 0)),
        Err(AdmissionError::ZeroWeight)
    );
    assert!(session.invalidated());
}
