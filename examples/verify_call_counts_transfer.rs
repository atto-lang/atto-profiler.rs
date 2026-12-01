//! Consume actual native/Wasm reference bytes through the public Rust decoder.
use atto_profiler::{call_counts::{Binding,Row,Snapshot,Precision,Error,decode_frame},evidence::BuildIdentity};
use std::io::Read;
fn row(site:u32,entered:u32,normal:u32,exceptional:u32)->Row {
    Row{site,entered,normal,exceptional,saturated:false}
}
fn main() {
    let path=std::env::args_os().nth(1).expect("binary fixture");
    let mut data=Vec::new();
    std::fs::File::open(path).expect("open").take(193).read_to_end(&mut data).expect("read");
    assert_eq!(data.len(),192);
    // Synthetic identity for a controlled reference fixture only, not attestation.
    let b=Binding{build:BuildIdentity{source_tree:[1;32],compiler:[2;32],configuration:[3;32],
        artifact:[4;32],semantic_manifest:[5;32],profile_map:[6;32],target:[7;32]},
        run:[8;16],instance:[9;16]};
    let sentinel=row(99,0,0,0);
    let mut storage=[[sentinel;2];3];
    let expected=[[row(1,0,0,0),row(2,0,0,0)],
        [row(1,6,4,2),row(2,6,3,3)],[row(1,8,5,3),row(2,8,4,4)]];
    for (i,out) in storage.iter_mut().enumerate() {
        let s=decode_frame(&data[i*64..(i+1)*64],b,&b,2,out).expect("reference frame");
        assert_eq!(s.ordinal,i as u64);
        assert_eq!(s.rows,&expected[i]);
    }
    let snaps:Vec<_>=storage.iter().enumerate().map(|(i,rows)|Snapshot{binding:b,ordinal:i as u64,rows}).collect();
    for i in 1..3 {
        assert_eq!(snaps[i].progress(&snaps[i-1],&b,2),Ok(Precision::Exact));
        for site in 1..=2 {
            let a=expected[i][site as usize-1]; let prev=expected[i-1][site as usize-1];
            assert_eq!(snaps[i].exact_delta(&snaps[i-1],&b,2,site),
                Ok(row(site,a.entered-prev.entered,a.normal-prev.normal,a.exceptional-prev.exceptional)));
        }
    }
    assert_eq!(snaps[1].progress(&snaps[2],&b,2),Err(Error::Order));
    // Attack the transport's last row; no prefix may survive failed decoding.
    for (offset,value) in [(44,1),(60,2),(63,1),(52,5)] {
        let mut bad=data[64..128].to_vec(); bad[offset]=value;
        let mut out=[sentinel;2];
        assert!(decode_frame(&bad,b,&b,2,&mut out).is_err());
        assert_eq!(out,[sentinel;2]);
    }
    println!("3 external frames, 4 exact deltas, reversed order and 4 transactional negative checks passed");
}
