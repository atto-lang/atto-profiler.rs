//! Admission of declared, quiescent scalar function-call snapshots.
//! No wire decoding, producer authentication, clock or span semantics.
use crate::evidence::{BuildIdentity, RunId};
pub const MAX_SITES: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Binding {
    pub build: BuildIdentity,
    pub run: RunId,
    pub instance: RunId,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub site: u32,
    pub entered: u32,
    pub normal: u32,
    pub exceptional: u32,
    pub saturated: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Identity, Inventory, Conservation, Saturation, Order, Regressed }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Precision { Exact, LowerBound }
#[derive(Clone, Copy, Debug)]
pub struct Snapshot<'a> {
    pub binding: Binding,
    pub ordinal: u64,
    pub rows: &'a [Row],
}
impl Snapshot<'_> {
    /// Caller supplies the independently checked inventory size and identity.
    /// A saturated observation is a lower bound, never exact.
    pub fn validate(&self, expected: &Binding, sites: usize) -> Result<(), Error> {
        if self.binding != *expected || !expected.build.valid()
            || expected.run == [0; 16] || expected.instance == [0; 16] {
            return Err(Error::Identity);
        }
        if sites == 0 || sites > MAX_SITES || self.rows.len() != sites {
            return Err(Error::Inventory);
        }
        for (i, row) in self.rows.iter().enumerate() {
            validate_row(row, (i + 1) as u32)?;
        }
        Ok(())
    }
    /// Validate monotone progression of every site, including saturated rows.
    /// LowerBound does not certify an exact delta. A reset or missing observation
    /// between snapshots cannot be detected from matching declared counters.
    pub fn progress(&self, prior: &Snapshot<'_>, expected: &Binding,
                    sites: usize) -> Result<Precision, Error> {
        self.validate(expected, sites)?;
        prior.validate(expected, sites)?;
        if self.ordinal <= prior.ordinal { return Err(Error::Order); }
        let mut precision = Precision::Exact;
        for (a,b) in self.rows.iter().zip(prior.rows) {
            if a.entered < b.entered || a.normal < b.normal || a.exceptional < b.exceptional
                || (b.saturated && !a.saturated) {
                return Err(Error::Regressed);
            }
            if a.saturated || b.saturated { precision = Precision::LowerBound; }
        }
        Ok(precision)
    }

    /// Exact differences only for a single non-resetting instance and
    /// strictly ordered, quiescent, lossless observations.
    pub fn exact_delta(&self, prior: &Snapshot<'_>, expected: &Binding,
                       sites: usize, site: u32) -> Result<Row, Error> {
        if self.progress(prior, expected, sites)? != Precision::Exact {
            return Err(Error::Saturation);
        }
        if site == 0 || site as usize > sites { return Err(Error::Inventory); }
        let mut delta = None;
        for (a,b) in self.rows.iter().zip(prior.rows) {
            let row = Row {
                site: a.site,
                entered: a.entered.checked_sub(b.entered).ok_or(Error::Regressed)?,
                normal: a.normal.checked_sub(b.normal).ok_or(Error::Regressed)?,
                exceptional: a.exceptional.checked_sub(b.exceptional).ok_or(Error::Regressed)?,
                saturated: false,
            };
            if u64::from(row.entered) != u64::from(row.normal) + u64::from(row.exceptional) {
                return Err(Error::Conservation);
            }
            if row.site == site { delta = Some(row); }
        }
        delta.ok_or(Error::Inventory)
    }
}

/// A snapshot of a program whose calls need not all have ended. Actors can wait
/// when it stops, and a cancelled call neither returns nor fails. `rows` have been
/// checked as far as that allows; nothing says which calls are still to end.
#[derive(Clone, Copy, Debug)]
pub struct OpenSnapshot<'a> {
    pub ordinal: u64,
    pub rows: &'a [Row],
}
impl Row {
    /// The calls that have neither returned nor failed. `None` if a count is clipped.
    pub fn unfinished(&self) -> Option<u32> {
        if self.saturated { return None; }
        self.entered.checked_sub(self.normal)?.checked_sub(self.exceptional)
    }
}

fn validate_open_row(row: &Row, site: u32) -> Result<(), Error> {
    if row.site != site { return Err(Error::Inventory); }
    let completed = u64::from(row.normal) + u64::from(row.exceptional);
    if row.saturated {
        // Every ended call was entered, so the entries are clipped first.
        if row.entered != u32::MAX { return Err(Error::Saturation); }
    } else if completed > u64::from(row.entered) {
        return Err(Error::Conservation);
    }
    Ok(())
}

fn validate_row(row: &Row, site: u32) -> Result<(), Error> {
    if row.site != site { return Err(Error::Inventory); }
    let completed = u64::from(row.normal) + u64::from(row.exceptional);
    if row.saturated {
        // With neither exit counter clipped, the sum is exact.
        // At exactly MAX entries no increment was dropped.
        let cap = u64::from(u32::MAX);
        if row.entered != u32::MAX || completed < cap
            || (completed == cap && row.normal != u32::MAX
                && row.exceptional != u32::MAX)
        {
            return Err(Error::Saturation);
        }
    } else if completed != u64::from(row.entered) {
        return Err(Error::Conservation);
    }
    Ok(())
}

/// Pilot snapshot frame: distinct from the fixed profiling event ABI.
/// Header: ASCII ATTOCC01, count:u32 LE, reserved:u32=0, ordinal:u64 LE.
/// Rows: site/entered/normal/exceptional:u32 LE, saturated:u8, three zero bytes.
/// External verified binding and inventory are mandatory; the frame alone
/// does not attest source, artifact, producer, order, loss, or quiescence.
pub const FRAME_HEADER: usize = 24;
pub const FRAME_ROW: usize = 20;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameError { Header, Length, Flags, Output, Admission(Error) }

fn le32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0],bytes[1],bytes[2],bytes[3]])
}
fn decode_row(bytes: &[u8]) -> Result<Row, FrameError> {
    if bytes[16] > 1 || bytes[17..20] != [0;3] { return Err(FrameError::Flags); }
    Ok(Row { site: le32(&bytes[0..4]), entered: le32(&bytes[4..8]),
        normal: le32(&bytes[8..12]), exceptional: le32(&bytes[12..16]),
        saturated: bytes[16] == 1 })
}

/// Bounded, allocation-free decoding into caller-owned rows. On any error
/// the output is untouched. A successful result borrows only the used prefix.
pub fn decode_frame<'a>(bytes: &[u8], binding: Binding, expected: &Binding,
                        sites: usize, out: &'a mut [Row])
                        -> Result<Snapshot<'a>, FrameError> {
    if binding != *expected || !expected.build.valid() || expected.run == [0;16]
        || expected.instance == [0;16] { return Err(FrameError::Admission(Error::Identity)); }
    let (ordinal, rows) = decode_rows(bytes, sites, out, validate_row)?;
    Ok(Snapshot { binding, ordinal, rows })
}

/// As `decode_frame`, for a program whose calls need not all have ended.
pub fn decode_open_frame<'a>(bytes: &[u8], sites: usize, out: &'a mut [Row])
                             -> Result<OpenSnapshot<'a>, FrameError> {
    let (ordinal, rows) = decode_rows(bytes, sites, out, validate_open_row)?;
    Ok(OpenSnapshot { ordinal, rows })
}

fn decode_rows<'a>(bytes: &[u8], sites: usize, out: &'a mut [Row],
                   validate: fn(&Row, u32) -> Result<(), Error>)
                   -> Result<(u64, &'a [Row]), FrameError> {
    if bytes.len() < FRAME_HEADER || &bytes[..8] != b"ATTOCC01"
        || bytes[12..16] != [0;4] { return Err(FrameError::Header); }
    let count = le32(&bytes[8..12]);
    if count == 0 || count > MAX_SITES as u32 || count as usize != sites {
        return Err(FrameError::Admission(Error::Inventory));
    }
    if bytes.len() != FRAME_HEADER + sites * FRAME_ROW { return Err(FrameError::Length); }
    if out.len() < sites { return Err(FrameError::Output); }
    let ordinal = u64::from_le_bytes(bytes[16..24].try_into().map_err(|_| FrameError::Header)?);
    let rows = &bytes[FRAME_HEADER..];
    // Validate every row before publishing any output. Immutable bytes cannot
    // change between passes in safe Rust.
    for (i, chunk) in rows.chunks_exact(FRAME_ROW).enumerate() {
        let row = decode_row(chunk)?;
        validate(&row, (i+1) as u32).map_err(FrameError::Admission)?;
    }
    for (slot, chunk) in out[..sites].iter_mut().zip(rows.chunks_exact(FRAME_ROW)) {
        *slot = decode_row(chunk)?;
    }
    Ok((ordinal, &out[..sites]))
}
