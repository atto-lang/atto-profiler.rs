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
            if row.site != (i + 1) as u32 { return Err(Error::Inventory); }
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
