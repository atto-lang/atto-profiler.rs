//! Linux process CPU counters and memory snapshots, not call-stack sampling.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub pid: u32,
    pub start_ticks: u64,
    pub user_ticks: u64,
    pub system_ticks: u64,
    pub virtual_bytes: u64,
    pub resident_pages: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Malformed,
    TooLong,
    IdentityMismatch,
    RegressedCounter,
}

impl Snapshot {
    /// CPU ticks accumulated in this process between snapshots.
    /// Conversion to time requires an independently supplied clock tick rate.
    pub fn cpu_delta(&self, old: &Self) -> Result<(u64, u64), Error> {
        if self.pid != old.pid || self.start_ticks != old.start_ticks {
            return Err(Error::IdentityMismatch);
        }
        Ok((
            self.user_ticks.checked_sub(old.user_ticks).ok_or(Error::RegressedCounter)?,
            self.system_ticks.checked_sub(old.system_ticks).ok_or(Error::RegressedCounter)?,
        ))
    }
}

/// Parse procfs stat field positions. The parenthesized command name may
/// contain whitespace, non-UTF8 bytes, and parentheses; only parse its suffix.
/// Resident pages are not live allocator bytes or an exact RSS measurement.
pub fn parse_stat(bytes: &[u8]) -> Result<Snapshot, Error> {
    if bytes.len() > 8192 {
        return Err(Error::TooLong);
    }
    let open = bytes.iter().position(|&b| b == b'(').ok_or(Error::Malformed)?;
    let close = bytes.iter().rposition(|&b| b == b')').ok_or(Error::Malformed)?;
    if close <= open || bytes.get(close + 1) != Some(&b' ') {
        return Err(Error::Malformed);
    }
    let pid = std::str::from_utf8(&bytes[..open]).map_err(|_| Error::Malformed)?
        .trim().parse::<u32>().map_err(|_| Error::Malformed)?;
    if pid == 0 {
        return Err(Error::Malformed);
    }
    let tail = std::str::from_utf8(&bytes[close+1..]).map_err(|_| Error::Malformed)?;
    let mut f = tail.split_ascii_whitespace();
    let state = f.next().ok_or(Error::Malformed)?;
    if state.len() != 1 || !state.as_bytes()[0].is_ascii_alphabetic() {
        return Err(Error::Malformed);
    }
    // Remaining iterator begins with field 4 (ppid).
    let user_ticks = f.nth(10).ok_or(Error::Malformed)?.parse().map_err(|_| Error::Malformed)?;
    let system_ticks = f.next().ok_or(Error::Malformed)?.parse().map_err(|_| Error::Malformed)?;
    let start_ticks = f.nth(6).ok_or(Error::Malformed)?.parse().map_err(|_| Error::Malformed)?;
    let virtual_bytes = f.next().ok_or(Error::Malformed)?.parse().map_err(|_| Error::Malformed)?;
    let resident_pages = f.next().ok_or(Error::Malformed)?.parse().map_err(|_| Error::Malformed)?;
    Ok(Snapshot { pid, start_ticks, user_ticks, system_ticks, virtual_bytes, resident_pages })
}

/// Observe only this process. No arbitrary process attachment.
#[cfg(target_os = "linux")]
pub fn read_self() -> std::io::Result<Snapshot> {
    use std::io::{Read, Error as IoError, ErrorKind};
    let mut buf = Vec::new();
    std::fs::File::open("/proc/self/stat")?.take(8193).read_to_end(&mut buf)?;
    let snapshot = parse_stat(&buf).map_err(|_| IoError::new(ErrorKind::InvalidData, "invalid proc stat"))?;
    if snapshot.pid != std::process::id() {
        return Err(IoError::new(ErrorKind::InvalidData, "unexpected process identity"));
    }
    Ok(snapshot)
}
