use atto_profiler::{Event, Recorder, Scope};

fn check<const N: usize>() {
    // All 256 binary event streams of length eight, including zero capacity.
    for bits in 0u64..256 {
        let mut recorder = Recorder::<N>::new();
        let mut expected = Vec::new();
        let mut lost = 0;
        for i in 0..8 {
            let event = Event::CpuSample {
                scope: if bits & (1 << i) == 0 { Scope::Guest } else { Scope::Host },
                site: i,
            };
            let admitted = expected.len() < N;
            assert_eq!(recorder.record(event), admitted);
            if admitted { expected.push(event); } else { lost += 1; }
            assert_eq!(recorder.events().collect::<Vec<_>>(), expected);
            assert_eq!(recorder.dropped(), lost);
        }
    }
}

#[test]
fn bounded_prefix_model_matches_actual_recorder() {
    check::<0>();
    check::<1>();
    check::<2>();
    check::<7>();
    check::<8>();
    check::<9>();
}
