use atto_profiler::evidence::*;
use atto_profiler::{TestMode, TestOutcome};

#[test]
fn clean_fuzz_receipt_requires_complete_nonempty_lossless_observation() {
    let build = BuildIdentity {
        source_tree: [1; 32], compiler: [2; 32], configuration: [3; 32],
        artifact: [4; 32], semantic_manifest: [5; 32], profile_map: [6; 32],
        target: [7; 32],
    };
    let session = Session {
        build, run: [1; 16], workload: [8; 32], environment: [9; 32],
        collector: [10; 32], measurement_policy: [11; 32],
        instrumentation: Instrumentation::Fuzz,
    };
    for complete in [false, true] {
        for dropped in [0, 1, u64::MAX] {
            for completed_cases in [0, 1, u64::MAX] {
                for finding in [None, Some([14; 32]), Some([0; 32])] {
                    for generator in [[0; 32], [12; 32]] {
                        for corpus in [[0; 32], [13; 32]] {
                            let receipt = Receipt {
                                build, run: session.run, mode: TestMode::Fuzz,
                                outcome: TestOutcome::NoFindingObserved,
                                observation: Observation::Fuzz {
                                    generator, corpus, seed: 0, completed_cases,
                                },
                                complete, dropped, finding,
                            };
                            let expected = complete && dropped == 0 && completed_cases > 0
                                && finding.is_none() && generator != [0; 32] && corpus != [0; 32];
                            assert_eq!(receipt.validate_for(&session).is_ok(), expected);
                        }
                    }
                }
            }
        }
    }
}
