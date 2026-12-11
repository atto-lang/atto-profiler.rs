//! Exhaustive bounded input-class differential of the actual single-ticket API.
use atto_profiler::suspension_timing::{DispatchKind, Edge, Error, Event, Identity, Outcome, Timing, Wait};

const ID: Identity = Identity { execution: 1, generation: 2, domain: 3, ticket: 4, clock: [5; 32] };
const TIMES: [u64; 4] = [0, 1, u64::MAX - 1, u64::MAX];
const SEQS: [u64; 5] = [0, 1, 2, 3, u64::MAX];
const EDGES: [Edge; 6] = [
    Edge::Wake(Outcome::Ready), Edge::Wake(Outcome::Cancelled), Edge::Wake(Outcome::Failed),
    Edge::Dispatch(DispatchKind::GuestReady), Edge::Dispatch(DispatchKind::Cleanup), Edge::RetireWithoutDispatch,
];

fn inputs() -> Vec<Event> {
    let mut events = Vec::new();
    for edge in EDGES {
        for identity in [ID, Identity { generation: 99, ..ID }] {
            for sequence in SEQS {
                for ns in TIMES {
                    events.push(Event { identity, sequence, ns, edge });
                }
            }
        }
    }
    events
}

type Reply = Result<Option<Timing>, Error>;

// Direct declarative admission predicate for the first and second observation.
// Independent of the implementation's private state and transition methods.
fn first(start: u64, a: Event) -> Reply {
    if a.identity != ID { return Err(Error::Identity); }
    if a.sequence != 1 { return Err(Error::Sequence); }
    if a.ns < start { return Err(Error::ClockRegression); }
    if !matches!(a.edge, Edge::Wake(_)) { return Err(Error::Transition); }
    Ok(None)
}

fn second(start: u64, a: Event, b: Event) -> Reply {
    if first(start, a).is_err() { return Err(Error::Invalid); }
    if b.identity != ID { return Err(Error::Identity); }
    if b.sequence != 2 { return Err(Error::Sequence); }
    if b.ns < start { return Err(Error::ClockRegression); }
    let Edge::Wake(outcome) = a.edge else { unreachable!() };
    if matches!(b.edge, Edge::Wake(_)) { return Err(Error::Transition); }
    if b.ns < a.ns { return Err(Error::ClockRegression); }
    let delay = (u128::from(b.ns) - u128::from(a.ns)) as u64;
    let (ready_queue_ns, cleanup_queue_ns) = match b.edge {
        Edge::Dispatch(DispatchKind::GuestReady) if outcome == Outcome::Ready => (Some(delay), None),
        Edge::Dispatch(DispatchKind::GuestReady) => return Err(Error::Transition),
        Edge::Dispatch(DispatchKind::Cleanup) => (None, Some(delay)),
        Edge::RetireWithoutDispatch => (None, None),
        Edge::Wake(_) => unreachable!(),
    };
    Ok(Some(Timing { raw_reason: 65536, outcome, wait_ns: (u128::from(a.ns) - u128::from(start)) as u64, ready_queue_ns, cleanup_queue_ns }))
}

#[test]
fn exhaustive_two_observation_classes_and_absorption() {
    let inputs = inputs();
    assert_eq!(inputs.len(), 240);
    let mut checked = 0usize;
    let (mut guest, mut cleanup, mut retired) = (0usize, 0usize, 0usize);
    for start in TIMES {
        for &a in &inputs {
            for &b in &inputs {
                let mut w = Wait::begin(ID, 65536, start).unwrap();
                assert_eq!(w.accept(a), first(start, a), "first: {start} {a:?}");
                let expected = second(start, a, b);
                assert_eq!(w.accept(b), expected, "second: {start} {a:?} {b:?}");
                let terminal = match expected {
                    Ok(Some(timing)) => {
                        assert!(!(timing.ready_queue_ns.is_some() && timing.cleanup_queue_ns.is_some()));
                        if timing.ready_queue_ns.is_some() { guest += 1; }
                        else if timing.cleanup_queue_ns.is_some() { cleanup += 1; }
                        else { retired += 1; }
                        if let Some(delay) = timing.ready_queue_ns.or(timing.cleanup_queue_ns) {
                            assert_eq!(u128::from(timing.wait_ns) + u128::from(delay), u128::from(b.ns) - u128::from(start));
                        }
                        Error::Finished
                    }
                    Err(_) => Error::Invalid,
                    Ok(None) => panic!("second edge must settle or reject"),
                };
                assert_eq!(w.mark_loss(), Err(terminal));
                assert_eq!(w.accept(a), Err(terminal));
                assert_eq!(w.accept(b), Err(terminal));
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 230400);
    assert_eq!((guest, cleanup, retired), (20, 60, 60));
    println!("SUSPENSION_ROLE_REFINEMENT_PASS cases={checked} guest={guest} cleanup={cleanup} retire={retired}");
}

#[test]
fn loss_before_or_after_wake_cannot_be_recovered() {
    for start in TIMES {
        for a in inputs() {
            let mut before = Wait::begin(ID, 65536, start).unwrap();
            assert_eq!(before.mark_loss(), Err(Error::Loss));
            assert_eq!(before.accept(a), Err(Error::Invalid));
            let mut after = Wait::begin(ID, 65536, start).unwrap();
            if after.accept(a) == Ok(None) {
                assert_eq!(after.mark_loss(), Err(Error::Loss));
                for b in inputs() { assert_eq!(after.accept(b), Err(Error::Invalid)); }
            } else {
                assert_eq!(after.mark_loss(), Err(Error::Invalid));
            }
        }
    }
}
