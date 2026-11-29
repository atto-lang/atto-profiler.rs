#![cfg(all(target_has_atomic = "64", target_has_atomic = "ptr", target_has_atomic = "8"))]
use atto_profiler::{abi::{Kind, Record, SIZE}, concurrent::{ConcurrentRecorder, PushError, SnapshotError}};

fn record(id: u64) -> Record {
    Record { kind: Kind::Allocation, stream: 1, sequence: 99, timestamp: id,
        site: 2, identity: id, generation: 1, value: 8 }
}

#[test]
fn zero_capacity_and_wrong_stream_are_explicit() {
    let mut r = ConcurrentRecorder::<0>::new(1).unwrap();
    assert_eq!(r.try_record(record(1)), Err(PushError::Full));
    let s = r.snapshot(&mut []).unwrap();
    assert_eq!(s.count, 0);
    assert!(s.loss);
    let mut r = ConcurrentRecorder::<1>::new(1).unwrap();
    let mut bad = record(1);
    bad.stream = 2;
    assert_eq!(r.try_record(bad), Err(PushError::Invalid));
    assert!(r.snapshot(&mut []).unwrap().loss);
}

#[test]
fn quiescent_export_and_no_overwrite() {
    let mut r = ConcurrentRecorder::<1>::new(1).unwrap();
    assert_eq!(r.try_record(record(1)), Ok(0));
    assert_eq!(r.try_record(record(2)), Err(PushError::Full));
    assert_eq!(r.snapshot(&mut []), Err(SnapshotError::OutputTooSmall));
    let mut out = [[0; SIZE]; 1];
    let s = r.snapshot(&mut out).unwrap();
    assert_eq!(s.count, 1);
    assert!(s.loss);
    let mut expected = record(1);
    expected.sequence = 0;
    assert_eq!(Record::decode(&out[0]), Ok(expected));
}

#[test]
fn threaded_producers_never_duplicate_slots() {
    for _ in 0..128 {
        let mut r = ConcurrentRecorder::<4>::new(1).unwrap();
        let results = std::thread::scope(|s| {
            let a = s.spawn(|| r.try_record(record(1)));
            let b = s.spawn(|| r.try_record(record(2)));
            [a.join().unwrap(), b.join().unwrap()]
        });
        let mut out = [[0; SIZE]; 4];
        let snapshot = r.snapshot(&mut out).unwrap();
        assert_eq!(snapshot.count, results.iter().filter(|x| x.is_ok()).count());
        assert_eq!(snapshot.loss, results.iter().any(|x| x.is_err()));
        let mut ids = std::collections::BTreeSet::new();
        for (i, bytes) in out[..snapshot.count].iter().enumerate() {
            let x = Record::decode(bytes).unwrap();
            assert_eq!(x.sequence, i as u64);
            assert!(ids.insert(x.identity));
        }
        for (i, result) in results.iter().enumerate() {
            if let Ok(slot) = result {
                assert_eq!(Record::decode(&out[*slot]).unwrap().identity, i as u64 + 1);
            }
        }
    }
}
