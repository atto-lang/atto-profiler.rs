//! Replay numeric bytes observed in JS #416 CI. Synthetic fixture binding
//! except observed artifact digest; no authenticated transport claim.
use atto_profiler::{call_counts::{Binding,Row,decode_frame},evidence::BuildIdentity};
fn hex<const N:usize>(s:&str)->[u8;N] {
    assert_eq!(s.len(),2*N);
    let mut b=[0;N];
    for (i,slot) in b.iter_mut().enumerate() {
        *slot=u8::from_str_radix(&s[2*i..2*i+2],16).unwrap();
    }
    b
}
#[test]
fn replay_observed_compiler_generated_js_snapshot() {
    let data=hex::<64>(include_str!("../conformance/js_call_counts_observed.hex").trim_end());
    let binding=Binding{build:BuildIdentity{source_tree:[1;32],compiler:[2;32],configuration:[3;32],
        artifact:hex("9e4f060eb2164db82d1a33bcf04dac19c492b1850eba838112ba2c941517443c"),semantic_manifest:[5;32],profile_map:[6;32],target:[7;32]},
        run:[8;16],instance:[9;16]};
    let sentinel=Row{site:99,entered:0,normal:0,exceptional:0,saturated:false};
    let mut out=[sentinel;3];
    let snapshot=decode_frame(&data,binding,&binding,2,&mut out).unwrap();
    assert_eq!(snapshot.ordinal,1);
    assert_eq!(snapshot.rows,&[
        Row{site:1,entered:6,normal:4,exceptional:2,saturated:false},
        Row{site:2,entered:6,normal:3,exceptional:3,saturated:false}]);
    assert_eq!(out[2],sentinel);
    let mut wrong=data; wrong[60]=2;
    let mut out=[sentinel;3];
    assert!(decode_frame(&wrong,binding,&binding,2,&mut out).is_err());
    assert_eq!(out,[sentinel;3]);
}
