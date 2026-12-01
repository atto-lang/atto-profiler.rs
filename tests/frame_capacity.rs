use atto_profiler::{call_counts::{Binding,Row,FrameError,Error,decode_frame,MAX_SITES,FRAME_HEADER,FRAME_ROW},evidence::BuildIdentity};

fn binding()->Binding {
    Binding { build:BuildIdentity { source_tree:[1;32],compiler:[2;32],configuration:[3;32],
        artifact:[4;32],semantic_manifest:[5;32],profile_map:[6;32],target:[7;32] },
        run:[8;16],instance:[9;16] }
}
const SENTINEL:Row=Row{site:0,entered:11,normal:22,exceptional:33,saturated:true};
fn put32(bytes:&mut [u8],off:usize,v:u32){bytes[off..off+4].copy_from_slice(&v.to_le_bytes());}
fn make_frame(n:usize)->(Vec<u8>,Vec<Row>){
    let mut b=vec![0;FRAME_HEADER+FRAME_ROW*n];
    b[..8].copy_from_slice(b"ATTOCC01");
    put32(&mut b,8,n as u32);
    b[16..24].copy_from_slice(&u64::MAX.to_le_bytes());
    let mut rows=Vec::with_capacity(n);
    for i in 0..n {
        let site=(i+1) as u32;
        let (normal,exceptional,saturated,entered)=if i%2==0 {(site,2,false,site+2)}
            else {(u32::MAX,site,true,u32::MAX)};
        let off=FRAME_HEADER+i*FRAME_ROW;
        put32(&mut b,off,site);put32(&mut b,off+4,entered);
        put32(&mut b,off+8,normal);put32(&mut b,off+12,exceptional);
        b[off+16]=u8::from(saturated);
        rows.push(Row{site,entered,normal,exceptional,saturated});
    }
    (b,rows)
}
#[test]
fn every_admitted_inventory_size_preserves_suffix(){
    for n in 1..=MAX_SITES {
        let (bytes,expected)=make_frame(n);
        let mut out=vec![SENTINEL;n+2];
        let s=decode_frame(&bytes,binding(),&binding(),n,&mut out).unwrap();
        assert_eq!(s.ordinal,u64::MAX);
        assert_eq!(s.rows,expected.as_slice());
        assert_eq!(s.validate(&binding(),n),Ok(()));
        assert_eq!(&out[n..],&[SENTINEL;2]);
    }
}
#[test]
fn maximum_inventory_rejects_every_truncation_and_every_bad_row(){
    let n=MAX_SITES;
    let (mut bytes,_)=make_frame(n);
    assert_eq!(bytes.len(),10264);
    let mut out=vec![SENTINEL;n+2];
    let original=out.clone();
    for len in 0..bytes.len(){
        assert!(decode_frame(&bytes[..len],binding(),&binding(),n,&mut out).is_err());
        assert_eq!(out,original);
    }
    for i in 0..n {
        let off=FRAME_HEADER+i*FRAME_ROW;
        for (delta,invalid,err) in [(0,0,FrameError::Admission(Error::Inventory)),
                                     (16,2,FrameError::Flags),(17,1,FrameError::Flags),
                                     (18,1,FrameError::Flags),(19,1,FrameError::Flags)] {
            // Replace the full site field for the inventory case.
            let old=bytes[off+delta..off+delta+if delta==0 {4}else{1}].to_vec();
            bytes[off+delta..off+delta+old.len()].fill(invalid);
            assert_eq!(decode_frame(&bytes,binding(),&binding(),n,&mut out).unwrap_err(),err);
            assert_eq!(out,original);
            bytes[off+delta..off+delta+old.len()].copy_from_slice(&old);
        }
        let old=bytes[off+4..off+8].to_vec();
        put32(&mut bytes,off+4,0);
        let err=if i%2==0 {Error::Conservation}else{Error::Saturation};
        assert_eq!(decode_frame(&bytes,binding(),&binding(),n,&mut out).unwrap_err(),FrameError::Admission(err));
        assert_eq!(out,original);
        bytes[off+4..off+8].copy_from_slice(&old);
    }
    assert_eq!(decode_frame(&bytes,binding(),&binding(),n,&mut out[..n-1]).unwrap_err(),FrameError::Output);
    assert_eq!(out,original);
    bytes.push(0);
    assert_eq!(decode_frame(&bytes,binding(),&binding(),n,&mut out).unwrap_err(),FrameError::Length);
    assert_eq!(out,original);
}
#[test]
fn count_over_limit_and_zero_cannot_publish(){
    let mut out=[SENTINEL;2];
    for n in [0,MAX_SITES+1]{
        let (bytes,_)=make_frame(n);
        assert_eq!(decode_frame(&bytes,binding(),&binding(),n,&mut out).unwrap_err(),FrameError::Admission(Error::Inventory));
        assert_eq!(out,[SENTINEL;2]);
    }
}
