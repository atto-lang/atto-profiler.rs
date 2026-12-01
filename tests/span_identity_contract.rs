use atto_profiler::span_clock::*;

const ID: Identity = Identity {
    run: [1;16], execution: 2, generation: 3, invocation: 4, site: 23, clock: [5;32],
};
fn ev(identity: Identity, sequence: u64, ns: u64, edge: Edge) -> Event {
    Event { identity, sequence, ns, edge }
}

#[test]
fn every_identity_dimension_is_independently_bound() {
    let alternatives = [
        Identity { run: [2;16], ..ID },
        Identity { execution: 17, ..ID },
        Identity { generation: 17, ..ID },
        Identity { invocation: 17, ..ID },
        Identity { site: 24, ..ID },
        Identity { clock: [6;32], ..ID },
    ];
    for other in alternatives {
        let mut span = Span::begin(ID, 10).unwrap();
        span.accept(ev(ID, 1, 12, Edge::Suspend)).unwrap();
        assert_eq!(span.accept(ev(other, 2, 13, Edge::Resume)), Err(Error::Identity));
        assert_eq!(span.accept(ev(ID, 2, 13, Edge::Finish(Outcome::Cancel))), Err(Error::Invalid));
        assert_eq!(span.completion(), None);
    }
}

#[test]
fn interleaved_independent_spans_and_terminal_accounting() {
    let other = Identity { execution: 99, ..ID };
    let mut a = Span::begin(ID, 0).unwrap();
    let mut b = Span::begin(other, 1).unwrap();
    assert_eq!(a.accept(ev(ID, 1, 2, Edge::Suspend)), Ok(None));
    assert_eq!(b.accept(ev(other, 1, 3, Edge::Suspend)), Ok(None));
    let x = a.accept(ev(ID, 2, 5, Edge::Finish(Outcome::ActorStop))).unwrap().unwrap();
    assert_eq!(x.identity, ID);
    assert_eq!((x.elapsed_ns, x.active_elapsed_ns, x.suspended_elapsed_ns), (5,2,3));
    assert_eq!(b.accept(ev(other, 2, 7, Edge::Resume)), Ok(None));
    let y = b.accept(ev(other, 3, 10, Edge::Finish(Outcome::Return))).unwrap().unwrap();
    assert_eq!(y.identity, other);
    assert_eq!((y.elapsed_ns, y.active_elapsed_ns, y.suspended_elapsed_ns), (9,5,4));
    assert_eq!(a.accept(ev(other, 3, 11, Edge::Resume)), Err(Error::Finished));
    assert_eq!(a.mark_loss(), Err(Error::Finished));
    assert_eq!(a.completion(), Some(x));
    assert_eq!(b.completion(), Some(y));
}

#[test]
fn suspended_loss_and_time_regression_cannot_publish() {
    for lost in [true, false] {
        let mut span = Span::begin(ID, 10).unwrap();
        span.accept(ev(ID, 1, 12, Edge::Suspend)).unwrap();
        if lost {
            assert_eq!(span.mark_loss(), Err(Error::Loss));
        } else {
            assert_eq!(span.accept(ev(ID, 2, 11, Edge::Finish(Outcome::Cancel))), Err(Error::ClockRegression));
        }
        assert_eq!(span.accept(ev(ID, 2, 14, Edge::Finish(Outcome::ActorStop))), Err(Error::Invalid));
        assert_eq!(span.completion(), None);
    }
}
