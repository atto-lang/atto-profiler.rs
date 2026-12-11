use atto_profiler::actor_latency::*;
use atto_profiler::evidence::{BuildIdentity, Instrumentation, Session};

const B: Binding = Binding {
    session: Session {
        build: BuildIdentity { source_tree: [1;32], compiler: [2;32], configuration: [3;32],
            artifact: [4;32], semantic_manifest: [5;32], profile_map: [6;32], target: [7;32] },
        run: [1;16], workload: [8;32], environment: [9;32], collector: [10;32],
        measurement_policy: [11;32], instrumentation: Instrumentation::ProfileProbes,
    },
    trace: [12;32], clock: [13;32], sidecar: [15;32], emission: Emission::Online, subject: Subject::CompiledGuest,
};
fn ev(seq: u64, actor: &'static str, message: &'static str, phase: Phase) -> Event<'static> {
    Event { seq, actor, generation: 1, message, phase,
        receiver: if matches!(phase, Phase::Start | Phase::Complete) { Some("r") } else { None } }
}
fn times(events: &[Event<'_>], ns: &[u64]) -> Vec<Time> {
    events.iter().zip(ns).map(|(e, &ns)| Time { seq:e.seq, ns }).collect()
}
fn run(events: &[Event<'_>], ns: &[u64]) -> Result<Summary, Error> {
    let admitted = events.iter().filter(|e| e.phase == Phase::Accept).count() as u64;
    let discarded = events.iter().filter(|e| e.phase == Phase::Discard).count() as u64;
    // Helper supplies a complete oracle count even for a truncated fixture.
    let oracle = OracleCounts { admitted, completed: admitted - discarded, discarded };
    summarize(B, B, true, 0, 100, oracle, events, &times(events, ns))
}

#[test]
fn overlapping_handlers_are_elapsed_not_cpu() {
    let rows = [ev(1,"a","m1",Phase::Accept), ev(2,"b","m2",Phase::Accept),
        ev(3,"a","m1",Phase::Start), ev(4,"b","m2",Phase::Start),
        ev(5,"a","m1",Phase::Complete), ev(6,"b","m2",Phase::Complete)];
    let s = run(&rows,&[0,1,2,3,12,13]).unwrap();
    assert_eq!(s.queue, Metric {count:2,sum_ns:4,max_ns:2});
    assert_eq!(s.handler_elapsed, Metric {count:2,sum_ns:20,max_ns:10});
    assert_eq!(s.discarded_queue.count,0);
}

#[test]
fn discarded_message_is_not_handler_or_started_queue() {
    let rows = [ev(1,"a","m1",Phase::Accept),ev(3,"a","m1",Phase::Discard)];
    let s = run(&rows,&[7,19]).unwrap();
    assert_eq!(s.discarded_queue,Metric {count:1,sum_ns:12,max_ns:12});
    assert_eq!(s.queue.count,0);
    assert_eq!(s.handler_elapsed.count,0);
}

#[test]
fn identity_loss_and_reconstructed_evidence_fail_closed() {
    let mut wrong = B;
    wrong.clock = [14;32];
    assert_eq!(summarize(B,wrong,true,0,1,OracleCounts::default(),&[],&[]),Err(Error::Identity));
    wrong = B; wrong.emission = Emission::Reconstructed;
    assert_eq!(summarize(wrong,wrong,true,0,1,OracleCounts::default(),&[],&[]),Err(Error::UnsupportedEvidence));
    wrong = B; wrong.subject = Subject::Reference;
    assert_eq!(summarize(wrong,wrong,true,0,1,OracleCounts::default(),&[],&[]),Err(Error::UnsupportedEvidence));
    assert_eq!(summarize(B,B,true,1,1,OracleCounts::default(),&[],&[]),Err(Error::Incomplete));
    assert_eq!(summarize(B,B,false,0,1,OracleCounts::default(),&[],&[]),Err(Error::Incomplete));
}

#[test]
fn lifecycle_timing_and_generation_mismatch() {
    let mut rows = [ev(1,"a","m",Phase::Accept),ev(2,"a","m",Phase::Start),
        ev(3,"a","m",Phase::Complete)];
    assert_eq!(run(&rows[..2],&[1,2]),Err(Error::Incomplete));
    assert_eq!(run(&rows,&[4,3,5]),Err(Error::ClockRegression));
    assert_eq!(run(&rows,&[1,2,1]),Err(Error::ClockRegression));
    assert_eq!(run(&rows,&[1,2]),Err(Error::MissingTiming));
    rows[2].generation = 2;
    assert_eq!(run(&rows,&[1,2,3]),Err(Error::Lifecycle));
    rows[2].generation = 1; rows[2].receiver = Some("other");
    assert_eq!(run(&rows,&[1,2,3]),Err(Error::Lifecycle));
    rows[2].receiver = Some("r"); rows[2].seq = 2;
    assert_eq!(run(&rows,&[1,2,3]),Err(Error::Sequence));
}

#[test]
fn empty_projection_is_not_positive_latency_evidence() {
    assert_eq!(run(&[],&[]),Ok(Summary::default()));
    assert_eq!(summarize(B,B,true,0,0,OracleCounts::default(),&[],&[]),Err(Error::Incomplete));
}

#[test]
fn omitted_complete_message_and_unbound_sidecar_are_rejected() {
    let rows = [ev(1,"a","m",Phase::Accept),ev(2,"a","m",Phase::Start),
        ev(3,"a","m",Phase::Complete)];
    let oracle = OracleCounts { admitted:2, completed:2, discarded:0 };
    assert_eq!(summarize(B,B,true,0,100,oracle,&rows,&times(&rows,&[1,2,3])),
        Err(Error::OracleCounts));
    let mut wrong = B; wrong.sidecar = [16;32];
    assert_eq!(summarize(B,wrong,true,0,100,OracleCounts::default(),&[],&[]),Err(Error::Identity));
    assert_eq!(summarize(B,B,true,0,100,OracleCounts {admitted:1,completed:1,discarded:0},&[],&[]),
        Err(Error::OracleCounts));
}


// Stress the exact projection budget and u128 accumulation; these are synthetic
// authenticated-input assumptions, not evidence of a runtime trace producer.
#[test]
fn full_event_budget_wide_aggregate_and_geometry() {
    for (completed, discarded) in [(0usize, 50_000usize), (33_332, 2)] {
        let count = completed + discarded;
        let ids: Vec<_> = (0..count).map(|i| format!("m{i}")).collect();
        let mut rows = Vec::with_capacity(100_000);
        let mut stamps = Vec::with_capacity(100_000);
        // Each event borrows a stable identifier from the prebuilt inventory.
        for (phase, limit, offset, ns) in [
            (Phase::Accept, count, 0, 0),
            (Phase::Start, completed, 0, u64::MAX - 1),
            (Phase::Complete, completed, 0, u64::MAX),
            (Phase::Discard, discarded, completed, u64::MAX),
        ] {
            for message in &ids[offset..offset + limit] {
                let seq = rows.len() as u64;
                rows.push(Event { seq, actor: "a", generation: 1, message,
                    receiver: if matches!(phase, Phase::Start | Phase::Complete) { Some("r") } else { None },
                    phase });
                stamps.push(Time { seq, ns });
            }
        }
        assert_eq!(rows.len(), 100_000);
        let oracle = OracleCounts { admitted: count as u64, completed: completed as u64, discarded: discarded as u64 };
        let result = summarize(B, B, true, 0, 100_000, oracle, &rows, &stamps).unwrap();
        let metric = |count: usize, duration: u64| Metric {
            count: count as u64, sum_ns: count as u128 * u128::from(duration),
            max_ns: if count == 0 { 0 } else { duration },
        };
        assert_eq!(result.queue, metric(completed, u64::MAX - 1));
        assert_eq!(result.handler_elapsed, metric(completed, 1));
        assert_eq!(result.discarded_queue, metric(discarded, u64::MAX));
        assert_eq!(result.queue.sum_ns + result.handler_elapsed.sum_ns + result.discarded_queue.sum_ns,
                   count as u128 * u128::from(u64::MAX));
        assert_eq!(summarize(B, B, true, 0, 100_001, oracle, &rows, &stamps), Err(Error::Budget));
        let wrong = OracleCounts { admitted: oracle.admitted + 1, completed: oracle.completed, discarded: oracle.discarded + 1 };
        assert_eq!(summarize(B, B, true, 0, 100_000, wrong, &rows, &stamps), Err(Error::OracleCounts));
    }
}
