use atto_profiler::{perf_adapter::*, abi::{Kind, Record}, evidence::*,
    guest::{Probe, ProbeKind}, retained::Clock};
const B: Binding = Binding {
    session: Session { build: BuildIdentity { source_tree:[1;32], compiler:[2;32],
        configuration:[3;32],artifact:[4;32],semantic_manifest:[5;32],
        profile_map:[6;32],target:[7;32] }, run:[1;16], workload:[8;32],
        environment:[9;32],collector:[10;32],measurement_policy:[11;32],
        instrumentation:Instrumentation::ProfileProbes },
    registry:[12;32], producer:[2;16], clock:[13;32], timing_receipt:[14;32], stream:7,
    unit:Unit::MonotonicNanoseconds,
};
const P: Probe<'static> = Probe {id:23,name:"actor.user_mail.queue",
    kind:ProbeKind::Span,sampling_divisor:1};
const S: SiteBinding = SiteBinding {site:1001,probe:23,clock:Clock::Wall,sampling_divisor:1};
const R: RawEvent = RawEvent {kind:1,trace_id:1,span_id:2,parent_span_id:0,
    probe_id:23,elapsed:8,value:-3};
const T: Timing = Timing::Exact {start_ns:2,end_ns:10};
#[test]
fn projection_preserves_source_and_uses_build_local_site() {
    let p = project_span(B,B,P,S,4,R,T).unwrap();
    assert_eq!(p.source,R);
    assert_eq!(p.binding,B);
    assert_eq!(p.timing,T);
    assert_eq!(p.record,Record {kind:Kind::SpanDuration,stream:7,sequence:4,timestamp:10,
        site:1001,identity:0,generation:0,value:8});
    let bytes = p.record.encode().unwrap();
    assert_eq!(bytes[1],4);
    assert_eq!(Record::decode(&bytes),Ok(p.record));
}
#[test]
fn kind_ordinals_never_alias_profiler_kinds() {
    for (n,k) in [(2,ProbeKind::Counter),(3,ProbeKind::Gauge),(4,ProbeKind::Instant)] {
        let raw = RawEvent {kind:n,..R};
        assert_eq!(project_span(B,B,P,S,0,raw,T),Err(Error::Probe));
        assert_eq!(project_span(B,B,Probe {kind:k,..P},S,0,raw,T),Err(Error::Unsupported));
    }
    for n in [i64::MIN,-1,0,5,i64::MAX] {
        assert_eq!(project_span(B,B,P,S,0,RawEvent {kind:n,..R},T),Err(Error::Kind));
    }
}
#[test]
fn explicit_zero_duration_only_and_no_unit_confusion() {
    let raw=RawEvent {elapsed:0,..R};
    assert_eq!(project_span(B,B,P,S,0,raw,Timing::MissingOrAmbiguous),Err(Error::Timing));
    assert_eq!(project_span(B,B,P,S,0,raw,Timing::Exact {start_ns:0,end_ns:0})
        .unwrap().record.value,0);
    assert_eq!(project_span(B,B,P,S,0,R,Timing::Exact {start_ns:10,end_ns:2}),Err(Error::Timing));
    assert_eq!(project_span(B,B,P,S,0,R,Timing::Exact {start_ns:1,end_ns:10}),Err(Error::Timing));
    for unit in [Unit::Cycles,Unit::Unknown] {
        let b=Binding {unit,..B};
        assert_eq!(project_span(b,b,P,S,0,R,T),Err(Error::Unit));
    }
    assert_eq!(project_span(B,B,P,SiteBinding {clock:Clock::Active,..S},0,R,T),Err(Error::Unsupported));
}
#[test]
fn bad_binding_and_wrong_site_fail_closed() {
    for b in [Binding {producer:[3;16],..B},Binding {clock:[0;32],..B},
        Binding {registry:[0;32],..B},Binding {stream:0,..B},Binding {timing_receipt:[0;32],..B}] {
        assert_eq!(project_span(B,b,P,S,0,R,T),Err(Error::Binding));
    }
    for site in [SiteBinding {probe:24,..S},SiteBinding {site:0,..S},
        SiteBinding {sampling_divisor:2,..S}] {
        assert_eq!(project_span(B,B,P,site,0,R,T),Err(Error::Site));
    }
    for raw in [RawEvent {span_id:0,..R},RawEvent {trace_id:-1,..R},
        RawEvent {parent_span_id:2,..R},RawEvent {elapsed:-1,..R}] {
        assert_eq!(project_span(B,B,P,S,0,raw,T),Err(Error::Fields));
    }
}

#[test]
fn finite_kind_unit_identity_timing_matrix() {
    let mut cases = 0;
    let mut accepted = 0;
    for k in [-1,0,1,2,3,4,5] {
        for (d, declared) in [(1,ProbeKind::Span),(2,ProbeKind::Counter),
            (3,ProbeKind::Gauge),(4,ProbeKind::Instant)] {
            for unit in [Unit::MonotonicNanoseconds,Unit::Cycles,Unit::Unknown] {
                for clock in [Clock::Wall,Clock::Active] {
                    for (a,b) in [(0_u64,0_u64),(0,1),(1,0),(1,2)] {
                        for e in [-1_i64,0,1,2] {
                            for good_id in [false,true] {
                                for exact in [false,true] {
                                    for good_site in [false,true] {
                                        let binding=Binding {unit,..B};
                                        let event_binding=if good_id {binding}
                                            else {Binding {producer:[9;16],..binding}};
                                        let probe=Probe {kind:declared,..P};
                                        let site=SiteBinding {clock,probe:if good_site {23} else {24},..S};
                                        let raw=RawEvent {kind:k,elapsed:e,..R};
                                        let timing=if exact {Timing::Exact {start_ns:a,end_ns:b}}
                                            else {Timing::MissingOrAmbiguous};
                                        let want=k==1 && d==1 && unit==Unit::MonotonicNanoseconds
                                            && clock==Clock::Wall && good_id && exact && good_site
                                            && e>=0 && b.checked_sub(a)==Some(e as u64);
                                        let got=project_span(binding,event_binding,probe,site,0,raw,timing);
                                        assert_eq!(got.is_ok(),want);
                                        if let Ok(p)=got {
                                            accepted+=1;
                                            assert_eq!(p.record.kind,Kind::SpanDuration);
                                            assert_eq!(p.record.value,e as u64);
                                            assert_eq!(p.timing,timing);
                                            assert_eq!(p.source,raw);
                                        }
                                        cases+=1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!((cases,accepted),(21504,3));
}

#[test]
fn identical_invalid_binding_does_not_pass() {
    for b in [Binding {clock:[0;32],..B},Binding {registry:[0;32],..B},
        Binding {producer:[0;16],..B},Binding {stream:0,..B},
        Binding {timing_receipt:[0;32],..B}] {
        assert_eq!(project_span(b,b,P,S,0,R,T),Err(Error::Binding));
    }
}
