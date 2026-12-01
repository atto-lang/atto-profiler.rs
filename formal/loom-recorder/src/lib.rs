//! Test-only crate: compile the same recorder and codec with Loom atomics.
#![forbid(unsafe_code)]
#![allow(dead_code)]

mod recorder_atomics {
    pub(crate) use loom::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
}
#[path = "../../../src/abi.rs"]
mod abi;
#[path = "../../../src/concurrent.rs"]
mod concurrent;

#[cfg(test)]
mod tests {
    use super::{abi::{Kind, Record, SIZE}, concurrent::{ConcurrentRecorder, PushError, SnapshotError}};
    use loom::{sync::Arc, thread};

    fn record(i:u64,valid:bool)->Record {
        Record{kind:Kind::Allocation,stream:if valid {7}else{8},
            sequence:99,timestamp:i+1,site:i+11,identity:i+21,generation:i+31,value:i+41}
    }
    fn check<const N:usize>(valid:[bool;2]) {
        let mut builder=loom::model::Builder::new();
        builder.preemption_bound=Some(2);
        builder.max_branches=1000;
        builder.check(move || {
            let recorder=Arc::new(ConcurrentRecorder::<N>::new(7).unwrap());
            let a=recorder.clone();
            let t1=thread::spawn(move || a.try_record(record(0,valid[0])));
            let b=recorder.clone();
            let t2=thread::spawn(move || b.try_record(record(1,valid[1])));
            let results=[t1.join().unwrap(),t2.join().unwrap()];
            let mut recorder=match Arc::try_unwrap(recorder) {
                Ok(r)=>r, Err(_)=>panic!("producer reference remained after join")
            };
            let count=results.iter().filter(|r|r.is_ok()).count();
            assert!(count<=N);
            if N==0 {assert_eq!(count,0);}
            if N>0 && valid.iter().any(|v|*v) {assert!(count>0);}
            let mut seen=[false;2];
            for (i,result) in results.iter().enumerate() {
                match result {
                    Ok(n)=>{assert!(valid[i] && *n<count && !seen[*n]);seen[*n]=true;}
                    Err(PushError::Invalid)=>assert!(!valid[i]),
                    Err(PushError::Full|PushError::Contended)=>assert!(valid[i]),
                }
            }
            assert!(seen[..count].iter().all(|v|*v));
            let mut empty=[[0xA5;SIZE];1];
            if count>0 {
                assert_eq!(recorder.snapshot(&mut empty[..0]),Err(SnapshotError::OutputTooSmall));
                assert_eq!(empty,[[0xA5;SIZE];1]);
            }
            let mut out=[[0xA5;SIZE];3];
            let snapshot=recorder.snapshot(&mut out).unwrap();
            assert_eq!(snapshot.count,count);
            assert_eq!(snapshot.loss,results.iter().any(|r|r.is_err()));
            for (i,result) in results.iter().enumerate() {
                if let Ok(n)=result {
                    let mut expected=record(i as u64,true);expected.sequence=*n as u64;
                    assert_eq!(Record::decode(&out[*n]),Ok(expected));
                }
            }
            assert!(out[count..].iter().all(|r|*r==[0xA5;SIZE]));
            let mut repeat=[[0xA5;SIZE];3];
            assert_eq!(recorder.snapshot(&mut repeat),Ok(snapshot));
            assert_eq!(repeat,out);
        });
    }
    #[test] fn zero_capacity(){check::<0>([true,true]);}
    #[test] fn one_slot_two_producers(){check::<1>([true,true]);}
    #[test] fn two_slots_two_producers(){check::<2>([true,true]);}
    #[test] fn invalid_and_valid(){check::<2>([true,false]);}
    #[test] fn both_invalid(){check::<2>([false,false]);}
}
