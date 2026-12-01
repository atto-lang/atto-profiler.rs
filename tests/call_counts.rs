use atto_profiler::{call_counts::{Binding,Row,Snapshot,Error},evidence::BuildIdentity};
fn binding()->Binding {
 Binding{build:BuildIdentity{source_tree:[1;32],compiler:[2;32],configuration:[3;32],artifact:[4;32],semantic_manifest:[5;32],profile_map:[6;32],target:[7;32]},run:[8;16],instance:[9;16]}
}
fn row(site:u32,entered:u32,normal:u32,exceptional:u32,saturated:bool)->Row {
 Row{site,entered,normal,exceptional,saturated}
}
fn snap(rows:&[Row],ordinal:u64)->Snapshot<'_>{Snapshot{binding:binding(),ordinal,rows}}
#[test]
fn quiescent_rows_and_exact_delta(){
 let a=[row(1,3,2,1,false),row(2,0,0,0,false)];
 let b=[row(1,6,4,2,false),row(2,2,1,1,false)];
 assert_eq!(snap(&b,2).exact_delta(&snap(&a,1),&binding(),2,1),Ok(row(1,3,2,1,false)));
 assert_eq!(snap(&b,2).exact_delta(&snap(&a,1),&binding(),2,2),Ok(row(2,2,1,1,false)));
 assert_eq!(snap(&b,1).exact_delta(&snap(&a,1),&binding(),2,2),Err(Error::Order));
 assert_eq!(snap(&a,3).exact_delta(&snap(&b,2),&binding(),2,2),Err(Error::Regressed));
}
#[test]
fn reject_missing_inventory_identity_and_inconsistent_rows(){
 for bad in [row(1,3,1,1,false),row(1,1,2,0,false),row(1,0,u32::MAX,u32::MAX,false)]{
  assert_eq!(snap(&[bad],1).validate(&binding(),1),Err(Error::Conservation));
 }
 assert_eq!(snap(&[row(2,0,0,0,false)],1).validate(&binding(),1),Err(Error::Inventory));
 assert_eq!(snap(&[],1).validate(&binding(),0),Err(Error::Inventory));
 let mut other=binding();other.instance=[10;16];
 assert_eq!(snap(&[row(1,0,0,0,false)],1).validate(&other,1),Err(Error::Identity));
}
#[test]
fn saturation_never_yields_exact_delta(){
 let max=u32::MAX;
 let a=[row(1,max,max,0,false)];
 let b=[row(1,max,max,0,true)];
 assert_eq!(snap(&a,1).validate(&binding(),1),Ok(()));
 assert_eq!(snap(&b,2).validate(&binding(),1),Ok(()));
 assert_eq!(snap(&b,2).exact_delta(&snap(&a,1),&binding(),1,1),Err(Error::Saturation));
 for r in [row(1,max,0,0,true),row(1,0,0,0,true)]{
  assert_eq!(snap(&[r],1).validate(&binding(),1),Err(Error::Saturation));
 }
}
#[test]
fn any_other_site_regression_invalidates_requested_delta(){
 let a=[row(1,0,0,0,false),row(2,2,2,0,false)];
 let b=[row(1,1,1,0,false),row(2,1,1,0,false)];
 assert_eq!(snap(&b,2).exact_delta(&snap(&a,1),&binding(),2,1),Err(Error::Regressed));
}

#[test]
fn saturated_progress_is_lower_bound_and_cannot_clear_or_regress() {
 use atto_profiler::call_counts::Precision;
 let m=u32::MAX;
 let a=[row(1,m,m,0,false),row(2,0,0,0,false)];
 let b=[row(1,m,m,0,true),row(2,1,1,0,false)];
 let c=[row(1,m,m,2,true),row(2,2,2,0,false)];
 assert_eq!(snap(&a,2).progress(&snap(&a,1),&binding(),2),Ok(Precision::Exact));
 assert_eq!(snap(&b,2).progress(&snap(&a,1),&binding(),2),Ok(Precision::LowerBound));
 assert_eq!(snap(&c,3).progress(&snap(&b,2),&binding(),2),Ok(Precision::LowerBound));
 assert_eq!(snap(&c,3).exact_delta(&snap(&b,2),&binding(),2,2),Err(Error::Saturation));
 assert_eq!(snap(&b,4).progress(&snap(&c,3),&binding(),2),Err(Error::Regressed));
 let cleared=[row(1,m,m,0,false),row(2,1,1,0,false)];
 assert_eq!(snap(&cleared,3).progress(&snap(&b,2),&binding(),2),Err(Error::Regressed));
 let other_regressed=[row(1,m,m,2,true),row(2,0,0,0,false)];
 assert_eq!(snap(&other_regressed,3).progress(&snap(&b,2),&binding(),2),Err(Error::Regressed));
 assert_eq!(snap(&c,2).progress(&snap(&b,2),&binding(),2),Err(Error::Order));
}

#[test]
fn reject_impossible_saturation_when_both_exit_counts_are_exact(){
 let max=u32::MAX;
 for (normal,exceptional) in [(1,max-1),(max-1,1),(max/2,max-max/2)] {
  assert_eq!(snap(&[row(1,max,normal,exceptional,true)],1).validate(&binding(),1),Err(Error::Saturation));
  assert_eq!(snap(&[row(1,max,normal,exceptional,false)],1).validate(&binding(),1),Ok(()));
 }
 // When either exit counter reaches the cap, a higher underlying
 // count remains possible, so the declared saturation is consistent.
 for (normal,exceptional) in [(max,0),(0,max),(max-1,2),(max,max)] {
  assert_eq!(snap(&[row(1,max,normal,exceptional,true)],1).validate(&binding(),1),Ok(()));
 }
}

#[test]
fn canonical_js_frame_and_transactional_negative_checks() {
 use atto_profiler::call_counts::{decode_frame,FrameError};
 // Shared golden: two quiescent function rows after six calls, ordinal 1.
 let bytes: [u8;64] = [
    65,84,84,79,67,67,48,49, 2,0,0,0, 0,0,0,0, 1,0,0,0,0,0,0,0,
    1,0,0,0, 6,0,0,0, 4,0,0,0, 2,0,0,0, 0,0,0,0,
    2,0,0,0, 6,0,0,0, 3,0,0,0, 3,0,0,0, 0,0,0,0,
 ];
 let sentinel=row(99,99,99,99,true);
 let mut out=[sentinel;3];
 let snap=decode_frame(&bytes,binding(),&binding(),2,&mut out).unwrap();
 assert_eq!(snap.ordinal,1);
 assert_eq!(snap.rows,&[row(1,6,4,2,false),row(2,6,3,3,false)]);
 assert_eq!(out[2],sentinel);
 for len in 0..bytes.len() {
    let mut out=[sentinel;3];
    assert!(decode_frame(&bytes[..len],binding(),&binding(),2,&mut out).is_err());
    assert_eq!(out,[sentinel;3]);
 }
 for (offset,val,err) in [(0,0,FrameError::Header),(12,1,FrameError::Header),
   (60,2,FrameError::Flags),(63,1,FrameError::Flags),
   (44,1,FrameError::Admission(Error::Inventory)),
   (52,4,FrameError::Admission(Error::Conservation))] {
    let mut bad=bytes; bad[offset]=val;
    let mut out=[sentinel;3];
    assert_eq!(decode_frame(&bad,binding(),&binding(),2,&mut out).unwrap_err(),err);
    assert_eq!(out,[sentinel;3]);
 }
 let mut out=[sentinel;1];
 assert_eq!(decode_frame(&bytes,binding(),&binding(),2,&mut out).unwrap_err(),FrameError::Output);
 assert_eq!(out,[sentinel;1]);
 let mut other=binding();other.instance=[11;16];
 let mut out=[sentinel;2];
 assert_eq!(decode_frame(&bytes,other,&binding(),2,&mut out).unwrap_err(),FrameError::Admission(Error::Identity));
 assert_eq!(out,[sentinel;2]);
 let mut extra=bytes.to_vec();extra.push(0);
 assert_eq!(decode_frame(&extra,binding(),&binding(),2,&mut out).unwrap_err(),FrameError::Length);
 assert_eq!(out,[sentinel;2]);
}
