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
