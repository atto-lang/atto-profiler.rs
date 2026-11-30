//! Emit a deterministic standalone Atto metadata smoke-test program.
fn main() {
    let source = atto_profiler::guest::generate_metadata(&[42, 7])
        .expect("fixed valid site IDs");
    print!("{source}");
    println!("fnc main(): int {{\n  return atto_profile_abi_version() + atto_profile_site_0() + atto_profile_site_1();\n}}");
}
