use atto_profiler::span_clock::*;

const ID: Identity = Identity {
    run: [1;16], execution: 2, generation: 3, invocation: 4, site: 23, clock: [5;32],
};
fn ev(sequence: u64, ns: u64, edge: Edge) -> Event {
    Event { identity: ID, sequence, ns, edge }
}

#[test]
fn logical_span_across_multiple_suspensions() {
    let mut span = Span::begin(ID, 0).unwrap();
    for (i, (ns, edge)) in [(2,Edge::Suspend),(5,Edge::Resume),
        (7,Edge::Suspend),(11,Edge::Resume)].into_iter().enumerate() {
        assert_eq!(span.accept(ev(i as u64+1,ns,edge)),Ok(None));
    }
    let c = span.accept(ev(5,13,Edge::Finish(Outcome::Return))).unwrap().unwrap();
    assert_eq!((c.elapsed_ns,c.active_elapsed_ns,c.suspended_elapsed_ns),(13,6,7));
    assert_eq!(span.accept(ev(6,14,Edge::Finish(Outcome::Return))),Err(Error::Finished));
    assert_eq!(span.completion(),Some(c));
}

#[test]
fn cancellation_while_suspended_does_not_require_synthetic_resume() {
    for outcome in [Outcome::Cancel,Outcome::ActorStop] {
        let mut span = Span::begin(ID, 10).unwrap();
        span.accept(ev(1,12,Edge::Suspend)).unwrap();
        let c = span.accept(ev(2,17,Edge::Finish(outcome))).unwrap().unwrap();
        assert_eq!((c.elapsed_ns,c.active_elapsed_ns,c.suspended_elapsed_ns),(7,2,5));
    }
    for outcome in [Outcome::Return,Outcome::Throw,Outcome::Raise,Outcome::Panic] {
        let mut span = Span::begin(ID, 10).unwrap();
        span.accept(ev(1,12,Edge::Suspend)).unwrap();
        assert_eq!(span.accept(ev(2,17,Edge::Finish(outcome))),Err(Error::Transition));
        assert_eq!(span.completion(),None);
    }
}

#[test]
fn identity_sequence_clock_and_loss_fail_closed() {
    let mut wrong = ev(1,2,Edge::Suspend); wrong.identity.generation += 1;
    for (event,error) in [(wrong,Error::Identity),(ev(2,2,Edge::Suspend),Error::Sequence),
        (ev(1,0,Edge::Suspend),Error::ClockRegression),(ev(1,2,Edge::Resume),Error::Transition)] {
        let mut span = Span::begin(ID,1).unwrap();
        assert_eq!(span.accept(event),Err(error));
        assert_eq!(span.accept(ev(1,2,Edge::Finish(Outcome::Return))),Err(Error::Invalid));
        assert_eq!(span.completion(),None);
    }
    let mut span = Span::begin(ID,0).unwrap();
    assert_eq!(span.mark_loss(),Err(Error::Loss));
    assert_eq!(span.accept(ev(1,2,Edge::Finish(Outcome::Return))),Err(Error::Invalid));
}

#[test]
fn zero_and_max_duration_are_representable() {
    let mut span = Span::begin(ID,0).unwrap();
    let c = span.accept(ev(1,0,Edge::Finish(Outcome::Return))).unwrap().unwrap();
    assert_eq!(c.elapsed_ns,0);
    let mut span = Span::begin(ID,0).unwrap();
    span.accept(ev(1,1,Edge::Suspend)).unwrap();
    let c = span.accept(ev(2,u64::MAX,Edge::Finish(Outcome::ActorStop))).unwrap().unwrap();
    assert_eq!(c.elapsed_ns,u64::MAX);
    assert_eq!(c.active_elapsed_ns,1);
    assert_eq!(c.suspended_elapsed_ns,u64::MAX-1);
    assert!(matches!(Span::begin(Identity { invocation:0,..ID },0),Err(Error::Identity)));
}
