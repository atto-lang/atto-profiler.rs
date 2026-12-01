#![allow(unexpected_cfgs)]
use atto_profiler::{call_counts::{Binding,Row,Snapshot,decode_frame},evidence::BuildIdentity};

fn binding()->Binding {
    Binding{build:BuildIdentity{source_tree:[1;32],compiler:[2;32],configuration:[3;32],
        artifact:[4;32],semantic_manifest:[5;32],profile_map:[6;32],target:[7;32]},
        run:[8;16],instance:[9;16]}
}
fn read32(b:&[u8],i:usize)->u32 {
    u32::from(b[i]) | (u32::from(b[i+1])<<8) | (u32::from(b[i+2])<<16) | (u32::from(b[i+3])<<24)
}
fn row_at(b:&[u8],i:usize)->Row {
    Row{site:read32(b,i),entered:read32(b,i+4),normal:read32(b,i+8),
        exceptional:read32(b,i+12),saturated:b[i+16]==1}
}
fn admissible(b:&[u8],sites:usize,same_binding:bool,output:usize)->bool {
    if !same_binding || !(1..=2).contains(&sites) || output<sites || b.len()!=24+20*sites {return false}
    if &b[..8]!=b"ATTOCC01" || read32(b,8)!=sites as u32 || read32(b,12)!=0 {return false}
    for j in 0..sites {
        let i=24+20*j;let r=row_at(b,i);
        if r.site!=(j+1) as u32 || b[i+16]>1 || b[i+17]!=0 || b[i+18]!=0 || b[i+19]!=0 {return false}
        let sum=u64::from(r.normal)+u64::from(r.exceptional);
        let c=u64::from(u32::MAX);
        if r.saturated {
            if u64::from(r.entered)!=c || !(sum>c || (sum==c && (u64::from(r.normal)==c || u64::from(r.exceptional)==c))) {return false}
        }else if sum!=u64::from(r.entered){return false}
    }
    true
}
fn check(bytes:&[u8],sites:usize,output:usize,same_binding:bool,initial:[Row;3]) {
    let expected=binding();let mut actual=expected;
    if !same_binding {actual.instance=[0;16];}
    let mut rows=initial;
    let result=decode_frame(bytes,actual,&expected,sites,&mut rows[..output]);
    let valid=admissible(bytes,sites,same_binding,output);
    assert_eq!(result.is_ok(),valid);
    match result {
        Ok(s)=>{
            assert_eq!(s.binding,expected);
            assert_eq!(s.ordinal,u64::from_le_bytes(bytes[16..24].try_into().unwrap()));
            assert_eq!(s.rows.len(),sites);
            for i in 0..sites {assert_eq!(s.rows[i],row_at(bytes,24+20*i));}
            assert!(Snapshot::validate(&s,&expected,sites).is_ok());
            assert_eq!(rows[sites..],initial[sites..]);
        }
        Err(_)=>assert_eq!(rows,initial),
    }
}
fn initial()->[Row;3] {
    core::array::from_fn(|i|Row{site:100+i as u32,entered:77,normal:99,exceptional:42,saturated:true})
}
fn frame()->[u8;65] {
    let mut b=[0;65];b[..8].copy_from_slice(b"ATTOCC01");b[8]=2;b[24]=1;b[44]=2;b
}
#[test]
fn deterministic_contract_regression(){
    let good=frame();
    for len in 0..=65 {for sites in [0,1,2,3,512,usize::MAX] {for output in 0..=3 {
        for same in [false,true] {check(&good[..len],sites,output,same,initial());}
    }}}
    for offset in 0..64 {for value in [0,1,2,127,255] {
        let mut bad=good;bad[offset]=value;check(&bad[..64],2,3,true,initial());
    }}
}

#[cfg(kani)]
mod proof {
    use super::*;
    #[kani::proof]
    #[kani::unwind(72)]
    fn arbitrary_frame_admission_and_transaction() {
        let bytes:[u8;65]=kani::any();
        let len:usize=kani::any();let sites:usize=kani::any();let output:usize=kani::any();
        kani::assume(len<=65 && output<=3);
        check(&bytes[..len],sites,output,kani::any(),initial());
    }

    // Partition the previous 0..=65-byte universal harness by length.
    // No successful frame in this domain has any length other than 44 or 64.
    // Keep arbitrary header/row bytes, site count, output capacity and binding.
    // At most two frame rows and three output rows are reachable here.
    // Bound candidate loop unrolling to eight, retaining unwinding assertions:
    // insufficient bounds must fail verification, never silently truncate paths.
    #[kani::proof]
    #[kani::unwind(8)]
    fn partition_one_row_length() {
        let bytes:[u8;44]=kani::any();
        let sites:usize=kani::any();
        let output:usize=kani::any();
        kani::assume(output<=3);
        check(&bytes,sites,output,kani::any(),initial());
    }
    #[kani::proof]
    #[kani::unwind(8)]
    fn partition_two_row_length() {
        let bytes:[u8;64]=kani::any();
        let sites:usize=kani::any();
        let output:usize=kani::any();
        kani::assume(output<=3);
        check(&bytes,sites,output,kani::any(),initial());
    }
    fn rejection_only(bytes:&[u8],sites:usize,output:usize,same_binding:bool) {
        let expected=binding();
        let mut actual=expected;
        if !same_binding {actual.instance=[0;16];}
        let mut rows=initial();
        assert!(!admissible(bytes,sites,same_binding,output));
        assert!(decode_frame(bytes,actual,&expected,sites,&mut rows[..output]).is_err());
        assert_eq!(rows,initial());
    }
    #[kani::proof]
    #[kani::unwind(72)]
    fn partition_truncated_header() {
        let bytes:[u8;23]=kani::any();
        let len:usize=kani::any();
        let output:usize=kani::any();
        kani::assume(len<=23 && output<=3);
        rejection_only(&bytes[..len],kani::any(),output,kani::any());
    }
    #[kani::proof]
    #[kani::unwind(8)]
    fn partition_noncanonical_length() {
        let bytes:[u8;65]=kani::any();
        let len:usize=kani::any();
        let output:usize=kani::any();
        kani::assume(len>=24 && len<=65 && len!=44 && len!=64 && output<=3);
        rejection_only(&bytes[..len],kani::any(),output,kani::any());
    }

    #[kani::proof]
    #[kani::unwind(72)]
    fn canonical_header_full_width_rows() {
        let mut bytes=frame();
        let fields:[u8;40]=kani::any();
        bytes[24..64].copy_from_slice(&fields);
        let ordinal:[u8;8]=kani::any();
        bytes[16..24].copy_from_slice(&ordinal);
        check(&bytes[..64],2,3,true,initial());
    }
    #[kani::proof]
    #[kani::unwind(72)]
    fn valid_two_row_success_nonvacuous() {
        let mut bytes=frame();
        for i in 0..2 {
            let n:u32=kani::any();let e:u32=kani::any();
            kani::assume(u64::from(n)+u64::from(e)<=u64::from(u32::MAX));
            let j=24+20*i;
            bytes[j+4..j+8].copy_from_slice(&(n+e).to_le_bytes());
            bytes[j+8..j+12].copy_from_slice(&n.to_le_bytes());
            bytes[j+12..j+16].copy_from_slice(&e.to_le_bytes());
        }
        let b=binding();let mut out=initial();
        assert!(decode_frame(&bytes[..64],b,&b,2,&mut out).is_ok());
        check(&bytes[..64],2,3,true,initial());
    }
}
