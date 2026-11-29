//! Normalized image-relative sampling model. No perf capture or ELF parsing yet.
use crate::{evidence::Digest, Scope};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CodeRange {
    pub start: u64,
    pub end: u64,
    pub site: u64,
    pub scope: Scope,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MapError {
    InvalidIdentity,
    InvalidRange,
    Overlap,
    TooManyRanges,
    ImageMismatch,
    ZeroWeight,
    MalformedSample,
}

pub struct SymbolMap {
    image: Digest,
    ranges: Vec<CodeRange>,
}

impl SymbolMap {
    pub fn new(image: Digest, mut ranges: Vec<CodeRange>) -> Result<Self, MapError> {
        if image == [0; 32] {
            return Err(MapError::InvalidIdentity);
        }
        if ranges.len() > 1_000_000 {
            return Err(MapError::TooManyRanges);
        }
        if ranges.iter().any(|r| r.start >= r.end || r.site == 0) {
            return Err(MapError::InvalidRange);
        }
        ranges.sort_unstable_by_key(|r| r.start);
        if ranges.windows(2).any(|p| p[0].end > p[1].start) {
            return Err(MapError::Overlap);
        }
        Ok(Self { image, ranges })
    }

    /// No nearest-symbol guessing. Unmapped addresses stay unknown.
    pub fn resolve(&self, sample: Sample) -> Result<Option<CodeRange>, MapError> {
        if sample.image != self.image {
            return Err(MapError::ImageMismatch);
        }
        if sample.weight == 0 {
            return Err(MapError::ZeroWeight);
        }
        let n = self.ranges.partition_point(|r| r.start <= sample.offset);
        Ok(n.checked_sub(1)
            .map(|i| self.ranges[i])
            .filter(|r| sample.offset < r.end))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Sample {
    pub image: Digest,
    pub offset: u64,
    /// Collector-specific period; not necessarily time.
    pub weight: u64,
}

/// Strict normalized adapter row: hex image digest, hex relative offset,
/// decimal positive sample period. Not raw perf-script format.
pub fn parse_sample(row: &str) -> Result<Sample, MapError> {
    if row.len() > 128 || !row.is_ascii() {
        return Err(MapError::MalformedSample);
    }
    let mut fields = row.split_ascii_whitespace();
    let image = fields.next().ok_or(MapError::MalformedSample)?;
    let offset = fields.next().ok_or(MapError::MalformedSample)?;
    let weight = fields.next().ok_or(MapError::MalformedSample)?;
    if fields.next().is_some() || image.len() != 64 || !offset.bytes().all(|b| b.is_ascii_hexdigit())
        || !weight.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(MapError::MalformedSample);
    }
    let mut digest = [0; 32];
    for (i, d) in digest.iter_mut().enumerate() {
        *d = u8::from_str_radix(&image[i*2..i*2+2], 16).map_err(|_| MapError::MalformedSample)?;
    }
    if digest == [0; 32] {
        return Err(MapError::InvalidIdentity);
    }
    let offset = u64::from_str_radix(offset, 16).map_err(|_| MapError::MalformedSample)?;
    let weight = weight.parse::<u64>().map_err(|_| MapError::MalformedSample)?;
    if weight == 0 {
        return Err(MapError::ZeroWeight);
    }
    Ok(Sample { image: digest, offset, weight })
}
