//! Host allocation witness for the projection only, not compiler/runtime telemetry.
use atto_profiler::suspension_timing::{DispatchKind, Edge, Error, Event, Identity, Outcome, Wait};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    alloc: usize,
    zeroed: usize,
    realloc: usize,
    dealloc: usize,
}
thread_local! {
    static COUNT: Cell<Option<Counts>> = const { Cell::new(None) };
}
fn record(f: impl FnOnce(&mut Counts)) {
    let _ = COUNT.try_with(|cell| {
        if let Some(mut counts) = cell.get() {
            f(&mut counts);
            cell.set(Some(counts));
        }
    });
}
struct Counting;
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(|c| c.alloc = c.alloc.saturating_add(1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(|c| c.zeroed = c.zeroed.saturating_add(1));
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(|c| c.realloc = c.realloc.saturating_add(1));
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record(|c| c.dealloc = c.dealloc.saturating_add(1));
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        COUNT.with(|c| c.set(None));
    }
}
fn measure<T>(f: impl FnOnce() -> T) -> (T, Counts) {
    COUNT.with(|c| {
        assert!(c.get().is_none(), "nested measurement");
        c.set(Some(Counts::default()));
    });
    let guard = Reset;
    let result = black_box(f());
    let counts = COUNT.with(|c| c.get().unwrap());
    drop(guard);
    (result, counts)
}
const ID: Identity = Identity { execution: 1, generation: 2, domain: 3, ticket: 4, clock: [5; 32] };
fn event(seq: u64, ns: u64, edge: Edge) -> Event {
    Event { identity: ID, sequence: seq, ns, edge }
}

#[test]
fn projection_allocates_nothing_for_success_rejection_and_loss() {
    // Positive allocator control, outside the measured projection.
    let (_, calibration) = measure(|| {
        let allocation = black_box(Box::new(black_box(42u64)));
        drop(allocation);
    });
    assert!(calibration.alloc >= 1 && calibration.dealloc >= 1,
            "allocation counter is not observing the test thread: {calibration:?}");

    for outcome in [Outcome::Ready, Outcome::Cancelled, Outcome::Failed] {
        for edge in [Edge::Dispatch(DispatchKind::GuestReady),
                     Edge::Dispatch(DispatchKind::Cleanup),
                     Edge::RetireWithoutDispatch] {
            let ((result, later), counts) = measure(|| {
                let mut wait = Wait::begin(black_box(ID), 3, 10).unwrap();
                assert_eq!(wait.accept(event(1, 30, Edge::Wake(black_box(outcome)))), Ok(None));
                let result = wait.accept(event(2, 37, black_box(edge)));
                let later = wait.accept(event(2, 37, edge));
                (result, later)
            });
            assert_eq!(counts, Counts::default(), "{outcome:?}/{edge:?}");
            if edge == Edge::Dispatch(DispatchKind::GuestReady) && outcome != Outcome::Ready {
                assert_eq!(result, Err(Error::Transition));
                assert_eq!(later, Err(Error::Invalid));
            } else {
                let timing = result.unwrap().unwrap();
                assert_eq!(timing.wait_ns, 20);
                assert_eq!(timing.ready_queue_ns,
                           (edge == Edge::Dispatch(DispatchKind::GuestReady)).then_some(7));
                assert_eq!(timing.cleanup_queue_ns,
                           (edge == Edge::Dispatch(DispatchKind::Cleanup)).then_some(7));
                assert_eq!(later, Err(Error::Finished));
            }
        }
    }
    let ((loss, rejected), counts) = measure(|| {
        let mut wait = Wait::begin(black_box(ID), 65536, 10).unwrap();
        (wait.mark_loss(), wait.accept(event(1, 11, Edge::Wake(Outcome::Ready))))
    });
    assert_eq!(counts, Counts::default());
    assert_eq!(loss, Err(Error::Loss));
    assert_eq!(rejected, Err(Error::Invalid));
    let (rejected, counts) = measure(|| {
        let mut wait = Wait::begin(black_box(ID), 1, 10).unwrap();
        wait.accept(Event { identity: Identity { generation: 9, ..ID },
                            ..event(1, 20, Edge::Wake(Outcome::Ready)) })
    });
    assert_eq!(counts, Counts::default());
    assert_eq!(rejected, Err(Error::Identity));
}
