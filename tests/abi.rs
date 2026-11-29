use atto_profiler::{abi::{Kind, Record, Error as WireError}, lifecycle::{Ledger, Error}};

fn rec(kind: Kind, seq: u64, generation: u64) -> Record {
    Record { kind, stream: 1, sequence: seq, timestamp: seq, site: 2,
        identity: 3, generation, value: if kind == Kind::Allocation { 8 } else { 0 } }
}

#[test]
fn wire_round_trip_and_golden() {
    let r = rec(Kind::Allocation,0,1);
    let b = r.encode().unwrap();
    assert_eq!(&b[..8], &[1,1,0,0,0,0,0,0]);
    assert_eq!(&b[8..16], &1u64.to_le_bytes());
    assert_eq!(&b[56..64], &8u64.to_le_bytes());
    assert_eq!(Record::decode(&b),Ok(r));
    for i in 2..8 {
        let mut bad = b;
        bad[i] = 1;
        assert_eq!(Record::decode(&bad),Err(WireError::Reserved));
    }
    assert_eq!(Record::decode(&b[..63]),Err(WireError::Length));
}

#[test]
fn lifetime_reuse_requires_new_generation() {
    let mut l = Ledger::new(1,1).unwrap();
    l.apply(rec(Kind::Allocation,0,1)).unwrap();
    l.apply(rec(Kind::Free,1,1)).unwrap();
    l.apply(rec(Kind::Allocation,2,2)).unwrap();
    assert_eq!(l.finish(3,0),Ok((8,8)));
    assert_eq!(l.apply(rec(Kind::Free,3,1)),Err(Error::Stale));
    assert_eq!(l.finish(3,0),Err(Error::Incomplete));
}

#[test]
fn gap_and_terminal_loss_fail_closed() {
    let mut l = Ledger::new(1,1).unwrap();
    l.apply(rec(Kind::Allocation,0,1)).unwrap();
    assert_eq!(l.finish(2,0),Err(Error::Incomplete));
    assert_eq!(l.finish(1,1),Err(Error::Incomplete));
    assert_eq!(l.apply(rec(Kind::Free,2,1)),Err(Error::Sequence));
    assert_eq!(l.finish(1,0),Err(Error::Incomplete));
}

#[test]
fn bounded_model_generation_conservation() {
    // 4^6 traces, independent small state model. One allocation identity.
    for mut trace in 0..4096 {
        let mut l = Ledger::new(1,1).unwrap();
        let mut max_gen = 0;
        let mut live = false;
        let mut valid = true;
        let mut peak = 0;
        for seq in 0..6 {
            let op = trace % 4;
            trace /= 4;
            let gen = (op % 2 + 1) as u64;
            let alloc = op < 2;
            if valid {
                if alloc {
                    valid = !live && gen > max_gen;
                    if valid { max_gen = gen; live = true; peak = 8; }
                } else {
                    valid = live && gen == max_gen;
                    if valid { live = false; }
                }
            }
            assert_eq!(l.apply(rec(if alloc { Kind::Allocation } else { Kind::Free },seq,gen)).is_ok(),valid);
            assert_eq!(l.finish(seq+1,0),if valid { Ok((if live {8} else {0},peak)) } else { Err(Error::Incomplete) });
        }
    }
}
