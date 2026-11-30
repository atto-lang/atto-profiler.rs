//! Build-time Atto source generation pilot. No runtime code injection.
use std::fmt::Write;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GenerateError {
    TooManySites,
    DuplicateSite,
    OutOfRange,
}

/// Generates only fixed identifier patterns and integer literals.
/// Site IDs are constrained to signed 32-bit values for the initial pilot.
/// The generated functions are metadata, not event recording hooks.
pub fn generate_metadata(sites: &[u32]) -> Result<String, GenerateError> {
    if sites.len() > 4096 {
        return Err(GenerateError::TooManySites);
    }
    let mut sorted = sites.to_vec();
    sorted.sort_unstable();
    if sorted.iter().any(|&s| s == 0 || s > i32::MAX as u32) {
        return Err(GenerateError::OutOfRange);
    }
    if sorted.windows(2).any(|p| p[0] == p[1]) {
        return Err(GenerateError::DuplicateSite);
    }
    let mut out = String::from("fnc atto_profile_abi_version(): int {\n  return 1;\n}\n");
    for (i, site) in sorted.iter().enumerate() {
        writeln!(&mut out, "fnc atto_profile_site_{i}(): int {{\n  return {site};\n}}")
            .expect("writing to String cannot fail");
    }
    Ok(out)
}

// Registry IDs are distinct from build-local semantic site ordinals.
// This is a typed host-side adapter for atto.perf-probes.v1, not a second registry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProbeKind {
    Span,
    Counter,
    Gauge,
    Instant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Probe<'a> {
    pub id: u32,
    pub name: &'a str,
    pub kind: ProbeKind,
    pub sampling_divisor: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryError {
    Budget,
    Id,
    Name,
    Sampling,
    Duplicate,
    SourceMismatch,
}

/// Host-only deterministic code generation, after the caller has validated
/// the manifest schema and provenance. The compiler must still check the
/// generated module, including reserved identifiers and import conflicts.
pub fn generate_registry(probes: &[Probe<'_>]) -> Result<String, RegistryError> {
    generate_registry_with_visibility(probes, ModuleVisibility::Default)
}

/// The module visibility is an explicit backend policy, not inferred from input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModuleVisibility {
    Default,
    Public,
}

pub fn generate_registry_with_visibility(
    probes: &[Probe<'_>],
    visibility: ModuleVisibility,
) -> Result<String, RegistryError> {
    use std::collections::BTreeSet;
    if probes.len() > 4096 {
        return Err(RegistryError::Budget);
    }
    let mut ids = BTreeSet::new();
    let mut symbols = BTreeSet::new();
    let mut rows = Vec::with_capacity(probes.len());
    for p in probes {
        if p.id == 0 || p.id > i32::MAX as u32 {
            return Err(RegistryError::Id);
        }
        if p.name.len() > 120 || !p.name.split('.').all(valid_segment) {
            return Err(RegistryError::Name);
        }
        if !(1..=65536).contains(&p.sampling_divisor) {
            return Err(RegistryError::Sampling);
        }
        let symbol = p.name.replace('.', "_");
        if !ids.insert(p.id) || !symbols.insert(symbol.clone()) {
            return Err(RegistryError::Duplicate);
        }
        rows.push((p.id, symbol));
    }
    rows.sort_unstable_by_key(|r| r.0);
    let mut out = String::from(match visibility {
        ModuleVisibility::Default => "define module PerfIds as\n",
        ModuleVisibility::Public => "define pub module PerfIds as\n",
    });
    for (id, symbol) in rows {
        writeln!(&mut out, "  pub fnc {symbol}() -> int {{ return {id}; }}")
            .expect("writing to String cannot fail");
    }
    out.push_str("end\n");
    Ok(out)
}

fn valid_segment(segment: &str) -> bool {
    let mut bytes = segment.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Static source parity only. Compare the canonical generated module after
/// removing blank/comment-only lines. Do not execute or parse arbitrary Atto.
pub fn verify_registry_source(
    probes: &[Probe<'_>],
    source: &str,
) -> Result<(), RegistryError> {
    verify_registry_source_with_visibility(probes, source, ModuleVisibility::Default)
}

pub fn verify_registry_source_with_visibility(
    probes: &[Probe<'_>],
    source: &str,
    visibility: ModuleVisibility,
) -> Result<(), RegistryError> {
    if source.len() > 1_000_000 {
        return Err(RegistryError::Budget);
    }
    let canonical = generate_registry_with_visibility(probes, visibility)?;
    let actual = source.lines().map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"));
    if !actual.eq(canonical.lines().map(str::trim)) {
        return Err(RegistryError::SourceMismatch);
    }
    Ok(())
}
