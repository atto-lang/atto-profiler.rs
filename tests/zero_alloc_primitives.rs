//! Executed allocator audit of reference primitives, not compiler/runtime AOT evidence.
//! The unsafe allocator forwarding is isolated to this integration-test binary.
use std::{alloc::{GlobalAlloc, Layout, System}, cell::Cell, hint::black_box};
use atto_profiler::{abi::{Kind, Record, SIZE}, call_counts::{self, Binding, Row},
    evidence::BuildIdentity, owner_capture::{Capture, Outcome}, Event, Recorder, Scope};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts { alloc: usize, realloc: usize, dealloc: usize }
thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static COUNTS: Cell<Counts> = const { Cell::new(Counts { alloc:0, realloc:0, dealloc:0 }) };
}
struct AuditAllocator;
fn note(which: u8) {
    if ACTIVE.try_with(Cell::get).unwrap_or(false) {
        let _ = COUNTS.try_with(|c| {
            let mut x = c.get();
            match which {
                0 => x.alloc = x.alloc.saturating_add(1),
                1 => x.realloc = x.realloc.saturating_add(1),
                _ => x.dealloc = x.dealloc.saturating_add(1),
            }
            c.set(x);
        });
    }
}
// SAFETY: preserve allocator layout/pointer contracts by forwarding unchanged.
// Thread-local counters are const-initialized, nonallocating, and cannot panic.
unsafe impl GlobalAlloc for AuditAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(0); unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(0); unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(1); unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note(2); unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: AuditAllocator = AuditAllocator;

struct DisableOnDrop;
impl Drop for DisableOnDrop {
    fn drop(&mut self) { ACTIVE.with(|a| a.set(false)); }
}
fn measure<T>(f: impl FnOnce() -> T) -> (T, Counts) {
    ACTIVE.with(|a| assert!(!a.get(), "nested measurement"));
    COUNTS.with(|c| c.set(Counts::default()));
    ACTIVE.with(|a| a.set(true));
    let guard = DisableOnDrop;
    let result = black_box(f());
    drop(guard);
    (result, COUNTS.with(Cell::get))
}
fn no_alloc<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let (result, counts) = measure(f);
    assert_eq!(counts, Counts::default(), "{name}");
    result
}
fn record() -> Record {
    Record {kind:Kind::Allocation, stream:1, sequence:77, timestamp:1,
        site:2, identity:3, generation:1, value:8}
}
fn binding() -> Binding {
    Binding {build:BuildIdentity {source_tree:[1;32],compiler:[2;32],
        configuration:[3;32],artifact:[4;32],semantic_manifest:[5;32],
        profile_map:[6;32],target:[7;32]},run:[8;16],instance:[9;16]}
}
#[test]
fn recorder_codec_and_decoder_do_not_call_rust_global_allocator() {
    // Explicit negative control: an allocation must be visible in this build.
    // black_box is not a proof against every optimizer; fail closed if missed.
    let (_, control) = measure(|| {
        let v = black_box(vec![black_box(42u8); 4096]);
        black_box(&v);
        drop(v);
    });
    assert!(control.alloc > 0 && control.dealloc > 0, "inactive allocation audit: {control:?}");

    let ev = Event::CpuSample {scope: Scope::Guest, site: 1};
    let (first, second, dropped, observed) = no_alloc("owner recorder", || {
        let mut r = Recorder::<1>::new();
        let first = r.record(ev);
        let second = r.record(ev);
        let dropped = r.dropped();
        let observed = r.events().next();
        (first, second, dropped, observed)
    });
    assert_eq!((first,second,dropped,observed),(true,false,1,Some(ev)));

    let bytes = no_alloc("encode", || record().encode()).unwrap();
    assert_eq!(no_alloc("decode", || Record::decode(&bytes)), Ok(record()));
    assert!(no_alloc("reject malformed record", || Record::decode(&bytes[..SIZE-1])).is_err());

    let mut slots = [[0xA5;SIZE];1];
    let storage = &mut slots;
    let mut disabled = no_alloc("disabled capture construction", move || Capture::new(storage,1,false)).unwrap();
    assert_eq!(no_alloc("disabled capture", || disabled.try_record(|| panic!("disabled factory invoked"))),Outcome::Disabled);
    let (receipt, prefix) = no_alloc("disabled export", || disabled.finish());
    assert!(!receipt.enabled && prefix.is_empty());
    let storage = &mut slots;
    let mut capture = no_alloc("enabled capture construction", move || Capture::new(storage,1,true)).unwrap();
    let mut wrong = record(); wrong.stream=2;
    assert_eq!(no_alloc("invalid capture", || capture.try_record(|| wrong)),Outcome::Invalid);
    assert_eq!(no_alloc("admitted capture", || capture.try_record(record)),Outcome::Recorded);
    assert_eq!(no_alloc("full capture", || capture.try_record(|| panic!("full factory invoked"))),Outcome::Full);
    let (receipt, prefix) = no_alloc("capture export", || capture.finish());
    assert_eq!((receipt.recorded,receipt.lost,prefix.len()),(1,2,1));

    let b = binding();
    let sentinel = Row {site:99,entered:99,normal:99,exceptional:99,saturated:true};
    let mut frame = [0u8; call_counts::FRAME_HEADER + call_counts::MAX_SITES * call_counts::FRAME_ROW];
    frame[..8].copy_from_slice(b"ATTOCC01");
    frame[8..12].copy_from_slice(&(call_counts::MAX_SITES as u32).to_le_bytes());
    for (i, row) in frame[24..].chunks_exact_mut(20).enumerate() {
        row[..4].copy_from_slice(&((i+1) as u32).to_le_bytes());
        row[4..8].copy_from_slice(&2u32.to_le_bytes());
        row[8..12].copy_from_slice(&1u32.to_le_bytes());
        row[12..16].copy_from_slice(&1u32.to_le_bytes());
    }
    let mut out = [sentinel;call_counts::MAX_SITES+1];
    let count = no_alloc("maximum frame decoder", || {
        call_counts::decode_frame(&frame,b,&b,call_counts::MAX_SITES,&mut out).map(|s| s.rows.len())
    });
    assert_eq!(count,Ok(call_counts::MAX_SITES));
    assert_eq!(out[call_counts::MAX_SITES],sentinel);
    out.fill(sentinel);
    let last = frame.len()-1;
    frame[last] = 1;
    assert!(no_alloc("reject last malformed row", || {
        call_counts::decode_frame(&frame,b,&b,call_counts::MAX_SITES,&mut out).map(|s| s.rows.len())
    }).is_err());
    assert!(out.iter().all(|x| *x==sentinel));

    #[cfg(all(target_has_atomic = "64",target_has_atomic = "ptr",target_has_atomic = "8"))]
    {
        use atto_profiler::concurrent::{ConcurrentRecorder, PushError, SnapshotError};
        let mut r = no_alloc("concurrent construction", || ConcurrentRecorder::<1>::new(1)).unwrap();
        assert_eq!(no_alloc("concurrent record", || r.try_record(record())),Ok(0));
        assert_eq!(no_alloc("concurrent full", || r.try_record(record())),Err(PushError::Full));
        assert_eq!(no_alloc("concurrent small output", || r.snapshot(&mut [])),Err(SnapshotError::OutputTooSmall));
        let mut out = [[0xA5;SIZE];2];
        let s = no_alloc("concurrent snapshot", || r.snapshot(&mut out)).unwrap();
        assert_eq!((s.count,s.loss),(1,true));
        assert_eq!(out[1],[0xA5;SIZE]);
    }
}


#[test]
fn span_lifecycle_and_snapshot_progress_do_not_allocate() {
    use atto_profiler::span_clock::{Edge, Error as SpanError, Event as SpanEvent, Identity, Outcome as SpanOutcome, Span};
    use atto_profiler::call_counts::{Error as CountError, Precision, Snapshot};
    // The allocator interception must be active on this test's own thread.
    let (_, control) = measure(|| {
        let v = black_box(vec![black_box(42u8); 4096]);
        black_box(&v);
        drop(v);
    });
    assert!(control.alloc > 0 && control.dealloc > 0);

    let id = Identity { run: [1;16], execution: 2, generation: 3, invocation: 4,
        site: 23, clock: [5;32] };
    let mut span = no_alloc("span begin", || Span::begin(id, 10)).unwrap();
    let event = |sequence, ns, edge| SpanEvent { identity: id, sequence, ns, edge };
    assert_eq!(no_alloc("span suspend", || span.accept(event(1,12,Edge::Suspend))), Ok(None));
    assert_eq!(no_alloc("span resume", || span.accept(event(2,17,Edge::Resume))), Ok(None));
    let c = no_alloc("span finish", || span.accept(event(3,20,Edge::Finish(SpanOutcome::Return)))).unwrap().unwrap();
    assert_eq!((c.elapsed_ns,c.active_elapsed_ns,c.suspended_elapsed_ns),(10,5,5));
    assert_eq!(no_alloc("sealed completion", || span.completion()), Some(c));
    assert_eq!(no_alloc("sealed loss rejection", || span.mark_loss()), Err(SpanError::Finished));

    let mut lost = no_alloc("second span begin", || Span::begin(id,0)).unwrap();
    assert_eq!(no_alloc("suspended span", || lost.accept(event(1,1,Edge::Suspend))), Ok(None));
    assert_eq!(no_alloc("loss invalidation", || lost.mark_loss()), Err(SpanError::Loss));
    assert_eq!(no_alloc("invalid span cannot publish", || lost.accept(event(2,3,Edge::Finish(SpanOutcome::Cancel)))), Err(SpanError::Invalid));

    let b = binding();
    let prior_rows = [Row {site:1,entered:3,normal:2,exceptional:1,saturated:false}];
    let next_rows = [Row {site:1,entered:5,normal:3,exceptional:2,saturated:false}];
    let clipped_rows = [Row {site:1,entered:u32::MAX,normal:u32::MAX,exceptional:2,saturated:true}];
    let prior = Snapshot {binding:b,ordinal:1,rows:&prior_rows};
    let next = Snapshot {binding:b,ordinal:2,rows:&next_rows};
    let clipped = Snapshot {binding:b,ordinal:3,rows:&clipped_rows};
    assert_eq!(no_alloc("snapshot validate", || next.validate(&b,1)),Ok(()));
    assert_eq!(no_alloc("snapshot progress", || next.progress(&prior,&b,1)),Ok(Precision::Exact));
    assert_eq!(no_alloc("exact delta", || next.exact_delta(&prior,&b,1,1)),
        Ok(Row {site:1,entered:2,normal:1,exceptional:1,saturated:false}));
    assert_eq!(no_alloc("reverse order rejection", || prior.progress(&next,&b,1)),Err(CountError::Order));
    assert_eq!(no_alloc("saturated progression", || clipped.progress(&next,&b,1)),Ok(Precision::LowerBound));
    assert_eq!(no_alloc("saturated delta rejection", || clipped.exact_delta(&next,&b,1,1)),Err(CountError::Saturation));
}
