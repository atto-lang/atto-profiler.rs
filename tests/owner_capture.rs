use atto_profiler::{abi::{Kind, Record, SIZE}, owner_capture::*};

fn event(action: u64) -> Record {
    Record { kind: Kind::SpanDuration, stream: 7, sequence: 99, timestamp: action,
        site: if action == 2 {0} else {23}, identity: 0, generation: 0, value: action }
}
#[test]
fn independent_prefix_and_lazy_factory_matrix() {
    let (mut cases, mut steps) = (0,0);
    for enabled in [false,true] {
        for cap in 0..=4 {
            for code in 0..729 {
                let mut slots = [[0xA5; SIZE]; 5];
                let mut capture = Capture::new(&mut slots[..cap],7,enabled).unwrap();
                let (mut n, mut calls, mut expected_calls, mut lost) = (code,0,0,0);
                let mut expected = Vec::new();
                for _ in 0..6 {
                    let a = n % 3; n /= 3;
                    let want = if !enabled { Outcome::Disabled }
                        else if expected.len()==cap { lost+=1; Outcome::Full }
                        else { expected_calls+=1; if a==2 {lost+=1;Outcome::Invalid}
                            else {expected.push(a as u64);Outcome::Recorded} };
                    assert_eq!(capture.try_record(|| {calls+=1;event(a as u64)}),want);
                    assert_eq!(calls,expected_calls);
                    steps+=1;
                }
                let (receipt, prefix) = capture.finish();
                assert_eq!(receipt.recorded,expected.len());
                assert_eq!(receipt.lost,lost);
                assert_eq!(receipt.nonempty_lossless(),enabled && !expected.is_empty() && lost==0);
                for (i, (&a,bytes)) in expected.iter().zip(prefix).enumerate() {
                    let mut want = event(a); want.sequence = i as u64;
                    assert_eq!(Record::decode(bytes),Ok(want));
                }
                assert!(slots[expected.len()..].iter().all(|s| *s==[0xA5;SIZE]));
                cases+=1;
            }
        }
    }
    assert_eq!((cases,steps),(7290,43740));
}
#[test]
fn wrong_stream_is_loss_not_a_record() {
    let mut slots = [[0xA5; SIZE];1];
    let mut c=Capture::new(&mut slots,7,true).unwrap();
    assert_eq!(c.try_record(|| Record {stream:8,..event(0)}),Outcome::Invalid);
    assert_eq!(c.try_record(|| event(1)),Outcome::Recorded);
    let (r,p)=c.finish();
    assert_eq!((r.recorded,r.lost),(1,1));
    assert_eq!(Record::decode(&p[0]).unwrap().sequence,0);
}
