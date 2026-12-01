use atto_profiler::retained::*;

const ID: Identity = Identity {
    typed_ir: [1; 32], plan: [2; 32], registry: [3; 32], artifact: [4; 32],
};
const SITE: Site = Site { id: 1001, probe: 23, clock: Clock::Active, sampling_divisor: 1 };
const fn row(edge_id: u32, edge: Edge) -> Obligation {
    Obligation { site: SITE.id, edge_id, edge, probe: SITE.probe,
        clock: SITE.clock, sampling_divisor: SITE.sampling_divisor }
}
const ROWS: [Obligation; 6] = [
    row(1, Edge::Entry), row(2, Edge::Return), row(3, Edge::Return),
    row(4, Edge::Cancel), row(5, Edge::Suspend), row(6, Edge::Resume),
];
fn plan<'a>(sites: &'a [Site], obligations: &'a [Obligation]) -> Plan<'a> {
    Plan { identity: ID, mode: Mode::Aot, sites, obligations }
}
fn census(retained: &[Obligation]) -> Census<'_> {
    Census { identity: ID, retained, linked_probe_runtime: true,
        reads_probe_clock: true, runtime_source_compilation: false }
}

#[test]
fn exact_concrete_edges_not_just_counts() {
    let sites = [SITE];
    let p = plan(&sites, &ROWS);
    let mut retained = ROWS;
    retained.reverse();
    assert_eq!(verify(p, census(&retained)), Ok(StructuralMatch { sites: 1, edges: 6 }));
    // Losing just one of two return edges must fail.
    assert_eq!(verify(p, census(&ROWS[..2])), Err(Error::Mismatch));
    retained[0] = retained[1];
    assert_eq!(verify(p, census(&retained)), Err(Error::DuplicateEdge));
    retained = ROWS;
    retained[2].edge = Edge::Throw;
    assert_eq!(verify(p, census(&retained)), Err(Error::Mismatch));
    retained = ROWS;
    retained[2].probe = 24;
    assert_eq!(verify(p, census(&retained)), Err(Error::InvalidEdge));
}

#[test]
fn terminal_and_suspend_resume_obligations_are_required() {
    let sites = [SITE];
    for rows in [&ROWS[..1], &ROWS[..5], &ROWS[1..]] {
        assert_eq!(verify(plan(&sites, rows), census(rows)), Err(Error::IncompleteSite));
    }
}

#[test]
fn off_mode_rejects_residual_clock_linkage_and_sites() {
    let mut p = plan(&[], &[]);
    p.mode = Mode::Off;
    let mut c = census(&[]);
    c.linked_probe_runtime = false;
    c.reads_probe_clock = false;
    assert_eq!(verify(p, c), Ok(StructuralMatch { sites: 0, edges: 0 }));
    c.reads_probe_clock = true;
    assert_eq!(verify(p, c), Err(Error::OffFootprint));
    c.reads_probe_clock = false;
    c.linked_probe_runtime = true;
    assert_eq!(verify(p, c), Err(Error::OffFootprint));
    c.linked_probe_runtime = false;
    c.retained = &ROWS;
    assert_eq!(verify(p, c), Err(Error::OffFootprint));
}

#[test]
fn identity_and_runtime_constraints() {
    let sites = [SITE];
    let p = plan(&sites, &ROWS);
    let mut c = census(&ROWS);
    c.identity.artifact = [5; 32];
    assert_eq!(verify(p, c), Err(Error::Identity));
    c = census(&ROWS);
    c.runtime_source_compilation = true;
    assert_eq!(verify(p, c), Err(Error::RuntimeCompilation));
    c.runtime_source_compilation = false;
    c.linked_probe_runtime = false;
    assert_eq!(verify(p, c), Err(Error::MissingRuntime));
}

#[test]
fn duplicate_sites_and_bounds_are_rejected() {
    assert_eq!(verify(plan(&[SITE, SITE], &ROWS), census(&ROWS)), Err(Error::DuplicateSite));
    assert_eq!(verify(plan(&[Site { sampling_divisor: 0, ..SITE }], &ROWS), census(&ROWS)),
        Err(Error::InvalidSite));
    assert_eq!(verify(plan(&vec![SITE; 4097], &[]), census(&[])), Err(Error::Budget));
}

#[test]
fn every_single_edge_deletion_and_metadata_change_fails() {
    let sites = [SITE];
    let p = plan(&sites, &ROWS);
    for i in 0..ROWS.len() {
        let mut retained = ROWS.to_vec();
        retained.remove(i);
        assert_eq!(verify(p, census(&retained)), Err(Error::Mismatch));
        for field in 0..4 {
            let mut retained = ROWS;
            match field {
                0 => retained[i].edge_id += 100,
                1 => retained[i].probe += 1,
                2 => retained[i].clock = Clock::Wall,
                _ => retained[i].sampling_divisor += 1,
            }
            assert!(verify(p, census(&retained)).is_err());
        }
    }
}

#[test]
fn hybrid_fails_closed_until_baseline_verification_exists() {
    let sites = [SITE];
    let mut p = plan(&sites, &ROWS);
    p.mode = Mode::Hybrid;
    assert_eq!(verify(p, census(&ROWS)), Err(Error::UnsupportedMode));
}

#[test]
fn all_subsets_and_permutations() {
    let sites = [SITE];
    let p = plan(&sites, &ROWS);
    for mask in 0..64 {
        let retained: Vec<_> = ROWS.iter().enumerate()
            .filter(|(i, _)| mask & (1 << *i) != 0).map(|(_, r)| *r).collect();
        assert_eq!(verify(p, census(&retained)).is_ok(), mask == 63);
    }
    fn permutations(p: Plan<'_>, rows: &mut [Obligation], i: usize) -> usize {
        if i == rows.len() {
            assert!(verify(p, census(rows)).is_ok());
            return 1;
        }
        let mut n = 0;
        for j in i..rows.len() {
            rows.swap(i, j);
            n += permutations(p, rows, i + 1);
            rows.swap(i, j);
        }
        n
    }
    let mut rows = ROWS;
    assert_eq!(permutations(p, &mut rows, 0), 720);
}
