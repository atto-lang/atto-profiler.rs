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
