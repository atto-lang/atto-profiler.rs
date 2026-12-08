//! Test-only allocator interception, scoped to the calling test thread.
//! Production retains forbid(unsafe_code); the allocator delegates to System.
#![cfg(all(target_has_atomic = "64", target_has_atomic = "ptr", target_has_atomic = "8"))]
use std::{alloc::{GlobalAlloc, Layout, System}, cell::Cell, hint::black_box};
use atto_profiler::{
    abi::{Kind, Record, SIZE},
    concurrent::{ConcurrentRecorder, PushError, SnapshotError},
    call_counts::{Binding, Row, decode_frame, MAX_SITES, FRAME_HEADER, FRAME_ROW},
    evidence::BuildIdentity,
};

thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}
fn observe() {
    let _ = COUNT.try_with(|c| {
        if let Some(n) = c.get() { c.set(Some(n.saturating_add(1))); }
    });
}
struct Audit;
unsafe impl GlobalAlloc for Audit {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        observe();
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        observe();
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        observe();
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOCATOR: Audit = Audit;
struct Reset;
impl Drop for Reset {
    fn drop(&mut self) { COUNT.with(|c| c.set(None)); }
}
fn measured(f: impl FnOnce()) -> usize {
    COUNT.with(|c| { assert!(c.get().is_none()); c.set(Some(0)); });
    let _reset = Reset;
    f();
    COUNT.with(|c| c.get().unwrap())
}
fn record() -> Record {
    Record { kind: Kind::Allocation, stream: 1, sequence: 99,
        timestamp: 10, site: 2, identity: 3, generation: 1, value: 8 }
}
fn binding() -> Binding {
    Binding { build: BuildIdentity { source_tree: [1;32], compiler: [2;32],
        configuration: [3;32], artifact: [4;32], semantic_manifest: [5;32],
        profile_map: [6;32], target: [7;32] }, run: [8;16], instance: [9;16] }
}
#[test]
fn profiler_paths_do_not_allocate_on_calling_thread() {
    // Exercise actual global allocation through an opaque, escaping pointer.
    let control = measured(|| {
        let l = Layout::new::<u64>();
        unsafe {
            let p = std::alloc::alloc(l);
            assert!(!p.is_null());
            black_box(p);
            std::alloc::dealloc(p,l);
        }
    });
    assert!(control > 0, "allocator interception did not observe positive control");
    let recorder = measured(|| {
        let mut r = ConcurrentRecorder::<2>::new(1).unwrap();
        let event = black_box(record());
        let encoded = event.encode().unwrap();
        assert_eq!(Record::decode(&encoded), Ok(event));
        let mut bad = event;
        bad.stream = 2;
        assert_eq!(r.try_record(bad), Err(PushError::Invalid));
        assert_eq!(r.try_record(event), Ok(0));
        assert_eq!(r.try_record(event), Ok(1));
        assert_eq!(r.try_record(event), Err(PushError::Full));
        assert_eq!(r.snapshot(&mut []), Err(SnapshotError::OutputTooSmall));
        let mut out = [[0xA5;SIZE];3];
        let s = r.snapshot(&mut out).unwrap();
        assert_eq!(s.count,2);
        assert!(s.loss);
        assert_eq!(out[2],[0xA5;SIZE]);
        for (i, bytes) in out[..2].iter().enumerate() {
            let mut expected = event;
            expected.sequence = i as u64;
            assert_eq!(Record::decode(bytes),Ok(expected));
        }
        black_box(out);
    });
    assert_eq!(recorder,0,"recorder/codec allocated");
    let decoder = measured(|| {
        let b = binding();
        let mut frame = [0u8; FRAME_HEADER + FRAME_ROW * MAX_SITES];
        frame[..8].copy_from_slice(b"ATTOCC01");
        frame[8..12].copy_from_slice(&(MAX_SITES as u32).to_le_bytes());
        for i in 0..MAX_SITES {
            let offset = FRAME_HEADER + FRAME_ROW * i;
            frame[offset..offset+4].copy_from_slice(&((i+1) as u32).to_le_bytes());
        }
        let sentinel = Row { site: 99, entered: 77, normal: 42, exceptional: 35, saturated: false };
        let mut out = [sentinel; MAX_SITES+1];
        let s = decode_frame(black_box(&frame),b,&b,MAX_SITES,&mut out).unwrap();
        assert_eq!(s.rows.len(), MAX_SITES);
        assert!(s.validate(&b, MAX_SITES).is_ok());
        assert_eq!(out[MAX_SITES], sentinel);
        let before = out;
        assert!(decode_frame(&frame[..frame.len()-1],b,&b,MAX_SITES,&mut out).is_err());
        assert_eq!(out,before);
        frame[FRAME_HEADER + (MAX_SITES-1)*FRAME_ROW + 17] = 1;
        assert!(decode_frame(&frame,b,&b,MAX_SITES,&mut out).is_err());
        assert_eq!(out,before);
        black_box(out);
    });
    assert_eq!(decoder,0,"decoder allocated");
}

#[test]
fn retention_snapshot_does_not_allocate_on_calling_thread() {
    use atto_profiler::lifecycle::{Ledger,Error};
    let mut l=Ledger::new(1,128).unwrap();
    for i in 0..128u64{
        l.apply(Record{kind:Kind::Allocation,stream:1,sequence:i,timestamp:i,site:i+1,identity:i+1,generation:1,value:16}).unwrap();
    }
    let n=measured(||{
        for now in 128..256u64{
            let s=black_box(&l).retention_snapshot(128,0,black_box(now)).unwrap();
            assert_eq!(s.live_bytes,2048);
            assert_eq!(s.live_allocations,128);
            assert_eq!(s.oldest.unwrap().age_ticks,now);
            assert_eq!(l.retention_snapshot(128,1,now),Err(Error::Incomplete));
        }
    });
    assert_eq!(n,0,"retention snapshot allocated");
}
