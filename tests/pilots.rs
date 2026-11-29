use atto_profiler::{Scope, analysis::*, guest::*, symbolizer::*};

#[test]
fn map_boundaries_and_identity() {
    let r = CodeRange { start: 16, end: 32, site: 1, scope: Scope::Core };
    let m = SymbolMap::new([1;32], vec![r]).unwrap();
    let mut s = Sample { image: [1;32], offset: 16, weight: 1 };
    assert_eq!(m.resolve(s), Ok(Some(r)));
    s.offset = 31;
    assert_eq!(m.resolve(s), Ok(Some(r)));
    s.offset = 32;
    assert_eq!(m.resolve(s), Ok(None));
    s.image = [2;32];
    assert_eq!(m.resolve(s), Err(MapError::ImageMismatch));
    assert!(matches!(SymbolMap::new([1;32], vec![r,r]), Err(MapError::Overlap)));
}

#[test]
fn normalized_sample_parser() {
    let row = format!("{} 10 7", "01".repeat(32));
    assert_eq!(parse_sample(&row), Ok(Sample { image: [1;32], offset: 16, weight: 7 }));
    assert!(parse_sample(&format!("{row} extra")).is_err());
    assert!(parse_sample(&format!("{} 10 0", "01".repeat(32))).is_err());
    assert!(parse_sample(&format!("{} 10 1", "é".repeat(32))).is_err());
}

#[test]
fn generated_source_is_canonical_and_bounded() {
    let a = generate_metadata(&[4,2]).unwrap();
    assert_eq!(a, generate_metadata(&[2,4]).unwrap());
    assert!(a.contains("fnc atto_profile_site_0(): int {\n  return 2;"));
    assert_eq!(generate_metadata(&[2,2]), Err(GenerateError::DuplicateSite));
    assert_eq!(generate_metadata(&[0]), Err(GenerateError::OutOfRange));
    assert_eq!(generate_metadata(&[u32::MAX]), Err(GenerateError::OutOfRange));
    assert_eq!(generate_metadata(&vec![1;4097]), Err(GenerateError::TooManySites));
}

fn access(event: usize, actor: u64) -> Access {
    Access { event, actor, allocation: 3, generation: 1, offset: 0, bytes: 8,
        write: true, atomic: false }
}

#[test]
fn candidate_respects_order_and_generation() {
    let a = access(0,1);
    let mut b = access(2,2);
    let g = HappensBefore::new(3, &[]).unwrap();
    assert_eq!(g.candidate(a,b,true), Ok(true));
    assert_eq!(g.candidate(a,b,false), Err(AnalysisError::Incomplete));
    let h = HappensBefore::new(3,&[(0,1),(1,2)]).unwrap();
    assert_eq!(h.candidate(a,b,true), Ok(false));
    b.generation = 2;
    assert_eq!(g.candidate(a,b,true), Ok(false));
    assert!(matches!(HappensBefore::new(3,&[(0,1),(1,0)]),Err(AnalysisError::Cycle)));
}

#[test]
fn disjoint_and_atomic_accesses() {
    let g = HappensBefore::new(2,&[]).unwrap();
    let mut a = access(0,1);
    let mut b = access(1,2);
    b.offset = 8;
    assert_eq!(g.candidate(a,b,true), Ok(false));
    b.offset = 7;
    assert_eq!(g.candidate(a,b,true), Ok(true));
    a.atomic = true;
    b.atomic = true;
    assert_eq!(g.candidate(a,b,true), Ok(false));
    b.atomic = false;
    assert_eq!(g.candidate(a,b,true), Ok(true));
}

#[test]
fn ratio_uses_wide_arithmetic() {
    assert_eq!(exceeds_ratio(150,100,3,2), Ok(true));
    assert_eq!(exceeds_ratio(149,100,3,2), Ok(false));
    assert_eq!(exceeds_ratio(u64::MAX,u64::MAX,3,2), Ok(false));
    assert_eq!(exceeds_ratio(1,0,3,2), Err(AnalysisError::InvalidBaseline));
}
