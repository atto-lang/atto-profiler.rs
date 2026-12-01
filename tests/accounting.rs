use atto_profiler::accounting::{Accounting, Error};
use atto_profiler::{Event, Recorder, Scope};

fn alloc(id: u64, bytes: u64) -> Event {
    Event::Alloc { id, bytes, site: 7 }
}

#[test]
fn recorder_retains_prefix_and_reports_loss() {
    let mut r = Recorder::<2>::new();
    assert!(r.record(alloc(1, 8)));
    assert!(r.record(Event::Free { id: 1 }));
    assert!(!r.record(alloc(2, 99)));
    assert_eq!(r.events().collect::<Vec<_>>(), vec![alloc(1, 8), Event::Free { id: 1 }]);
    assert_eq!(r.dropped(), 1);
    let mut a = Accounting::new();
    for e in r.events() {
        a.apply(e).unwrap();
    }
    a.mark_loss(r.dropped());
    assert_eq!(a.allocation_totals(), None);
}

#[test]
fn zero_capacity_is_safe() {
    let mut r = Recorder::<0>::new();
    assert!(!r.record(alloc(1, 1)));
    assert_eq!(r.events().count(), 0);
    assert_eq!(r.dropped(), 1);
}

#[test]
fn allocation_conservation_and_peak() {
    let mut a = Accounting::new();
    a.apply(alloc(1, 8)).unwrap();
    a.apply(alloc(2, 16)).unwrap();
    a.apply(Event::Free { id: 1 }).unwrap();
    assert_eq!(a.allocation_totals(), Some((16, 24, 24)));
    a.apply(Event::Free { id: 2 }).unwrap();
    assert_eq!(a.allocation_totals(), Some((0, 24, 24)));
}

#[test]
fn invalid_stream_fails_closed() {
    let mut a = Accounting::new();
    a.apply(alloc(1, 8)).unwrap();
    assert_eq!(a.apply(alloc(1, 16)), Err(Error::DuplicateAllocation));
    assert_eq!(a.allocation_totals(), None);
    assert_eq!(a.apply(Event::Free { id: 1 }), Err(Error::InvalidStream));
    let mut b = Accounting::new();
    assert_eq!(b.apply(Event::Free { id: 42 }), Err(Error::UnknownFree));
    assert_eq!(b.allocation_totals(), None);
}

#[test]
fn overflow_does_not_report_exact_totals() {
    let mut a = Accounting::new();
    a.apply(alloc(1, u64::MAX)).unwrap();
    assert_eq!(a.apply(alloc(2, 1)), Err(Error::Overflow));
    assert_eq!(a.allocation_totals(), None);
}

#[test]
fn samples_are_partitioned_by_physical_scope() {
    let mut a = Accounting::new();
    for scope in [Scope::Guest, Scope::Alloc, Scope::Guest] {
        a.apply(Event::CpuSample { scope, site: 7 }).unwrap();
    }
    assert_eq!(a.observed_samples(Scope::Guest, 7), 2);
    assert_eq!(a.observed_samples(Scope::Alloc, 7), 1);
}

#[test]
fn bounded_reference_model() {
    // Exhaustively explore 4^5 ordered traces over two allocation IDs.
    let ops = [alloc(1, 3), alloc(2, 5), Event::Free { id: 1 }, Event::Free { id: 2 }];
    for mut trace in 0..1024 {
        let mut a = Accounting::new();
        let mut live = [false; 2];
        let mut peak = 0;
        let mut total = 0;
        let mut valid = true;
        for _ in 0..5 {
            let op = trace % 4;
            trace /= 4;
            let slot = op % 2;
            let is_alloc = op < 2;
            if live[slot] == is_alloc {
                valid = false;
            }
            let result = a.apply(ops[op]);
            assert_eq!(result.is_ok(), valid);
            if valid {
                live[slot] = is_alloc;
                if is_alloc {
                    total += [3, 5][slot];
                }
                let bytes = if live[0] { 3 } else { 0 } + if live[1] { 5 } else { 0 };
                peak = peak.max(bytes);
                assert_eq!(a.allocation_totals(), Some((bytes, peak, total)));
            } else {
                assert_eq!(a.allocation_totals(), None);
            }
        }
    }
}

#[test]
fn cumulative_overflow_after_free_invalidates_exact_accounting() {
    let mut a = Accounting::new();
    a.apply(alloc(1, u64::MAX)).unwrap();
    a.apply(Event::Free { id: 1 }).unwrap();
    assert_eq!(a.allocation_totals(), Some((0, u64::MAX, u64::MAX)));
    // A reused identity and zero-byte allocation are valid, but a
    // nonzero allocation would overflow the cumulative (not live) total.
    a.apply(alloc(1, 0)).unwrap();
    a.apply(Event::Free { id: 1 }).unwrap();
    assert_eq!(a.apply(alloc(1, 1)), Err(Error::Overflow));
    assert!(!a.stream_valid());
    assert_eq!(a.allocation_totals(), None);
    assert_eq!(a.apply(alloc(2, 0)), Err(Error::InvalidStream));
}

#[test]
fn zero_loss_preserves_exactness_but_nonzero_loss_is_irreversible() {
    let mut a = Accounting::new();
    a.apply(alloc(1, 8)).unwrap();
    a.mark_loss(0);
    assert_eq!(a.allocation_totals(), Some((8, 8, 8)));
    a.mark_loss(1);
    a.mark_loss(0);
    assert!(!a.stream_valid());
    assert_eq!(a.allocation_totals(), None);
    assert_eq!(a.apply(Event::Free { id: 1 }), Err(Error::InvalidStream));
}
