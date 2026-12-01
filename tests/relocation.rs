use atto_profiler::{Scope, symbolizer::*};
const KEY: MappingKey = MappingKey { run: [1;16], process: 7, incarnation: 1,
    generation: 2, image: [3;32] };
const MAP: Mapping = Mapping { key: KEY, start: 0x7000, end: 0x8000,
    file_offset: 0x1000, first_sequence: 1, end_sequence: 4 };
const SEG: ExecutableSegment = ExecutableSegment { file_offset: 0x1100,
    file_size: 0x100, linked_address: 0x401100 };
fn sample(ip:u64, sequence:u64) -> AddressSample {
    AddressSample { key: KEY, sequence, ip, weight: 9 }
}
#[test]
fn relocates_pie_or_fixed_address_to_same_semantic_site() {
    let code = SymbolMap::new(KEY.image, vec![CodeRange { start: 0x1100, end: 0x1200,
        site: 42, scope: Scope::Guest }]).unwrap();
    let a = relocate(MAP, &[SEG], 0x400000, sample(0x7110,2)).unwrap().unwrap();
    let moved = Mapping { key: MappingKey { generation: 3, ..KEY }, start: 0x9000, end: 0xa000, ..MAP };
    let b = relocate(moved, &[SEG], 0x400000, AddressSample { key: moved.key, ..sample(0x9110,2) }).unwrap().unwrap();
    assert_eq!(a,b);
    assert_eq!(code.resolve(a).unwrap().unwrap().site,42);
}
#[test]
fn boundaries_and_padding_remain_unknown() {
    assert_eq!(relocate(MAP,&[SEG],0x400000,sample(0x70ff,1)),Ok(None));
    assert!(relocate(MAP,&[SEG],0x400000,sample(0x7100,1)).unwrap().is_some());
    assert!(relocate(MAP,&[SEG],0x400000,sample(0x71ff,3)).unwrap().is_some());
    assert_eq!(relocate(MAP,&[SEG],0x400000,sample(0x7200,3)),Ok(None));
    assert_eq!(relocate(MAP,&[SEG],0x400000,sample(0x8000,3)),Err(RelocationError::Address));
}
#[test]
fn rejects_stale_generation_and_outside_lifetime() {
    let mut s = sample(0x7110,2);
    s.key.generation -= 1;
    assert_eq!(relocate(MAP,&[SEG],0x400000,s),Err(RelocationError::Identity));
    for seq in [0,4] {
        assert_eq!(relocate(MAP,&[SEG],0x400000,sample(0x7110,seq)),Err(RelocationError::Lifetime));
    }
}
#[test]
fn ambiguity_overflow_and_zero_weight_are_not_guessed() {
    let s=sample(0x7110,2);
    assert_eq!(relocate(MAP,&[SEG,SEG],0x400000,s),Err(RelocationError::Ambiguous));
    let overflow = Mapping { file_offset:u64::MAX,..MAP };
    assert_eq!(relocate(overflow,&[SEG],0x400000,s),Err(RelocationError::Overflow));
    assert_eq!(relocate(MAP,&[SEG],0x400000,AddressSample {weight:0,..s}),Err(RelocationError::Weight));
    assert_eq!(relocate(MAP,&[SEG],0x500000,s),Err(RelocationError::Segment));
}
#[test]
fn bounded_relocation_reference_model() {
    let (mut count,mut mapped,mut missing,mut invalid)=(0,0,0,0);
    for start in 0..4 { for len in 1..=4 { for file in 0..4 {
    for fs in 0..4 { for sl in 1..=4 { for ip in 0..9 { for seq in 0..5 {
        let m = Mapping {key:KEY,start,end:start+len,file_offset:file,first_sequence:1,end_sequence:4};
        let seg = ExecutableSegment {file_offset:fs,file_size:sl,linked_address:10};
        let actual=relocate(m,&[seg],0,sample(ip,seq));
        let row=(0..len).find(|i|start+i==ip).map(|i|file+i);
        let expected=if !(1..4).contains(&seq) {
            Err(RelocationError::Lifetime)
        } else if let Some(f)=row {
            Ok((0..sl).find(|i|fs+i==f).map(|i|Sample {image:KEY.image,offset:10+i,weight:9}))
        } else {Err(RelocationError::Address)};
        assert_eq!(actual,expected);
        count+=1;
        match actual {Ok(Some(_))=>mapped+=1,Ok(None)=>missing+=1,Err(_)=>invalid+=1}
    }}}}}}}
    assert_eq!((count,mapped,missing,invalid),(46080,3504,4176,38400));
}
