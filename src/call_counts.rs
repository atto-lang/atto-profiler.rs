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
            if row.site != (i + 1) as u32 { return Err(Error::Inventory); }
            let completed = u64::from(row.normal) + u64::from(row.exceptional);
            if row.saturated {
                if row.entered != u32::MAX || completed < u64::from(u32::MAX) {
                    return Err(Error::Saturation);
                }
            } else if completed != u64::from(row.entered) {
                return Err(Error::Conservation);
            }
        }
        Ok(())
    }
    /// Exact differences only for a single non-resetting instance and
    /// strictly ordered, quiescent, lossless observations.
    pub fn exact_delta(&self, prior: &Snapshot<'_>, expected: &Binding,
                       sites: usize, site: u32) -> Result<Row, Error> {
        self.validate(expected, sites)?;
        prior.validate(expected, sites)?;
        if self.ordinal <= prior.ordinal { return Err(Error::Order); }
        if site == 0 || site as usize > sites { return Err(Error::Inventory); }
        let mut delta = None;
        for (a,b) in self.rows.iter().zip(prior.rows) {
            if a.saturated || b.saturated { return Err(Error::Saturation); }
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
