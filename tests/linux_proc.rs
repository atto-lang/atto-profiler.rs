use atto_profiler::linux_proc::{parse_stat, Error};

#[test]
fn parses_fields_after_tricky_comm() {
    // fields 4 through 24; distinct values catch index mistakes.
    let mut data = b"42 (weird ) command \xff) R ".to_vec();
    data.extend((4..=24).map(|n| n.to_string()).collect::<Vec<_>>().join(" ").as_bytes());
    let s = parse_stat(&data).unwrap();
    assert_eq!(s.pid, 42);
    assert_eq!(s.user_ticks, 14);
    assert_eq!(s.system_ticks, 15);
    assert_eq!(s.start_ticks, 22);
    assert_eq!(s.virtual_bytes, 23);
    assert_eq!(s.resident_pages, 24);
    let mut newer = s;
    newer.user_ticks += 8;
    assert_eq!(newer.cpu_delta(&s), Ok((8, 0)));
    assert_eq!(s.cpu_delta(&newer), Err(Error::RegressedCounter));
    newer.start_ticks += 1;
    assert_eq!(newer.cpu_delta(&s), Err(Error::IdentityMismatch));
}

#[test]
fn rejects_bad_input() {
    assert_eq!(parse_stat(b"42 (x) R 1"), Err(Error::Malformed));
    assert_eq!(parse_stat(&[b'x';8193]), Err(Error::TooLong));
}

#[test]
#[cfg(target_os = "linux")]
fn reads_real_self_procfs() {
    let s = atto_profiler::linux_proc::read_self().unwrap();
    assert_eq!(s.pid, std::process::id());
    assert!(s.virtual_bytes > 0);
}
