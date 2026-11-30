use atto_profiler::guest::{generate_registry, verify_registry_source, Probe, ProbeKind, RegistryError};

fn probe(id: u32, name: &str) -> Probe<'_> {
    Probe { id, name, kind: ProbeKind::Span, sampling_divisor: 1 }
}

#[test]
fn shared_registry_fixture_is_deterministic() {
    let mut rows = [
        probe(23, "actor.user_mail.queue"),
        probe(24, "actor.user_mail.dispatch"),
        probe(25, "scheduler.turn.queue"),
        probe(26, "future.waiter.notify"),
        probe(27, "map.set"),
        probe(28, "map.get_optional"),
        probe(29, "map.delete"),
    ];
    let source = generate_registry(&rows).unwrap();
    assert_eq!(source.lines().count(), 9);
    assert!(source.contains("pub fnc actor_user_mail_queue() -> int { return 23; }"));
    assert!(source.contains("pub fnc map_delete() -> int { return 29; }"));
    rows.reverse();
    assert_eq!(generate_registry(&rows).unwrap(), source);
    assert_eq!(verify_registry_source(&rows, &format!("// producer comment\n{source}")), Ok(()));
}

#[test]
fn registry_rejects_renumbering_and_unknown_declarations() {
    let rows = [probe(23, "actor.user_mail.queue")];
    let source = generate_registry(&rows).unwrap();
    assert_eq!(
        verify_registry_source(&rows, &source.replace("return 23", "return 24")),
        Err(RegistryError::SourceMismatch)
    );
    assert_eq!(
        verify_registry_source(&rows, &format!("{source}fnc other(): int {{ return 0; }}")),
        Err(RegistryError::SourceMismatch)
    );
}

#[test]
fn registry_rejects_invalid_names_and_collisions() {
    for name in ["", "a..b", "a.2b", "a;end", "a.b\n", "A.b", "é.b"] {
        assert_eq!(generate_registry(&[probe(1, name)]), Err(RegistryError::Name));
    }
    assert_eq!(
        generate_registry(&[probe(1, "a.b"), probe(2, "a_b")]),
        Err(RegistryError::Duplicate)
    );
    assert_eq!(
        generate_registry(&[probe(1, "a.b"), probe(1, "x.y")]),
        Err(RegistryError::Duplicate)
    );
}

#[test]
fn registry_rejects_limits_and_invalid_sampling() {
    assert_eq!(generate_registry(&[probe(0, "a")]), Err(RegistryError::Id));
    assert_eq!(generate_registry(&[probe(u32::MAX, "a")]), Err(RegistryError::Id));
    let mut p = probe(1, "a");
    for divisor in [0, 65537] {
        p.sampling_divisor = divisor;
        assert_eq!(generate_registry(&[p]), Err(RegistryError::Sampling));
    }
    assert_eq!(generate_registry(&vec![p; 4097]), Err(RegistryError::Budget));
    assert_eq!(verify_registry_source(&[], &" ".repeat(1_000_001)), Err(RegistryError::Budget));
}

#[test]
fn visibility_is_explicit_and_does_not_change_ids() {
    use atto_profiler::guest::{generate_registry_with_visibility,
        verify_registry_source_with_visibility, ModuleVisibility};
    let rows = [probe(23, "actor.user_mail.queue")];
    let public = generate_registry_with_visibility(&rows, ModuleVisibility::Public).unwrap();
    assert!(public.starts_with("define pub module PerfIds as\n"));
    assert_eq!(verify_registry_source(&rows, &public), Err(RegistryError::SourceMismatch));
    assert_eq!(verify_registry_source_with_visibility(&rows, &public, ModuleVisibility::Public), Ok(()));
    assert_eq!(public.replacen("define pub module", "define module", 1), generate_registry(&rows).unwrap());
}
