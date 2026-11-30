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

/// Identity of one executable mapping in one process incarnation.
/// The collector must independently bind this to image bytes and mapping events.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MappingKey {
    pub run: [u8; 16],
    pub process: u64,
    pub incarnation: u64,
    pub generation: u64,
    pub image: Digest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mapping {
    pub key: MappingKey,
    pub start: u64,
    pub end: u64,
    pub file_offset: u64,
    pub first_sequence: u64,
    pub end_sequence: u64,
}

/// Normalized file-backed executable PT_LOAD segment, not a raw ELF parser.
/// Page padding and non-file-backed bytes are not symbolized.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExecutableSegment {
    pub file_offset: u64,
    pub file_size: u64,
    pub linked_address: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AddressSample {
    pub key: MappingKey,
    pub sequence: u64,
    pub ip: u64,
    pub weight: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelocationError {
    Identity, Mapping, Lifetime, Address, Segment, Ambiguous, Overflow, Weight, Budget,
}

/// Translate a captured runtime instruction pointer to image-relative linked
/// address using independently validated mapping metadata. No nearest-symbol
/// fallback; no cross-process/epoch attribution; no ASLR guessing.
pub fn relocate(mapping: Mapping, segments: &[ExecutableSegment], link_base: u64,
    sample: AddressSample) -> Result<Option<Sample>, RelocationError> {
    use RelocationError::*;
    let key = mapping.key;
    if key != sample.key || key.run == [0;16] || key.process == 0
        || key.incarnation == 0 || key.generation == 0 || key.image == [0;32] {
        return Err(Identity);
    }
    let size = mapping.end.checked_sub(mapping.start).filter(|&n| n != 0)
        .ok_or(Mapping)?;
    mapping.file_offset.checked_add(size).ok_or(Overflow)?;
    if mapping.first_sequence >= mapping.end_sequence { return Err(Mapping); }
    if sample.sequence < mapping.first_sequence || sample.sequence >= mapping.end_sequence {
        return Err(Lifetime);
    }
    if sample.ip < mapping.start || sample.ip >= mapping.end { return Err(Address); }
    if sample.weight == 0 { return Err(Weight); }
    if segments.len() > 4096 { return Err(Budget); }
    let file = mapping.file_offset.checked_add(sample.ip - mapping.start).ok_or(Overflow)?;
    let mut resolved = None;
    for segment in segments {
        if segment.file_size == 0 || segment.linked_address < link_base { return Err(Segment); }
        let end = segment.file_offset.checked_add(segment.file_size).ok_or(Overflow)?;
        segment.linked_address.checked_add(segment.file_size).ok_or(Overflow)?;
        if file >= segment.file_offset && file < end {
            if resolved.is_some() { return Err(Ambiguous); }
            let linked = segment.linked_address.checked_add(file - segment.file_offset).ok_or(Overflow)?;
            resolved = Some(Sample { image: key.image, offset: linked - link_base, weight: sample.weight });
        }
    }
    Ok(resolved)
}
