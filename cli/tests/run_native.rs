//! `atto-profiler run-native` on objects compiled here in the shape that
//! `orescranelift emit-profile-nominal-object-v1` emits, and (opt in) on the
//! output of the real compiler.
#![cfg(unix)]
use atto_profiler::trace::{parse_json, Json};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::process::Command;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn dir(name: &str) -> Dir {
    let path = std::env::temp_dir().join(format!("atto-run-calls-{}-{name}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    Dir(path)
}
fn map(object: &[u8], kinds: &[&str]) -> String {
    let (artifact, one) = (format!("{:x}", Sha256::digest(object)), "1".repeat(64));
    let sites: Vec<String> = kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| {
            format!(r#"{{"semantic_id":"p.atto::f{i}/0","kind":"{kind}","symbol":"f{i}/0","file":"p.atto","line":{},"column":5}}"#, i + 1)
        })
        .collect();
    format!(
        r#"{{"version":1,"build":{{"source_tree":"sha256:{one}","artifact_sha256":"{artifact}","compiler_sha256":"{one}","config_sha256":"{one}","backend":"atto-source.cranelift","target":"test-nominal-object"}},"sites":[{}]}}"#,
        sites.join(",")
    )
}
/// A guest with three functions whose entry point runs `body`.
fn guest(name: &str, body: &str) -> Dir {
    let dir = dir(name);
    let source = format!(
        "#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\nint helper(void);\nint64_t atto_prof_calls_v1[9];\n#define c atto_prof_calls_v1\n\
         int32_t oreslang_nominal_entry_v1(int64_t *out) {{ {body} }}\n"
    );
    std::fs::write(dir.0.join("g.c"), source).unwrap();
    let cc = Command::new("cc").current_dir(&dir.0).args(["-c", "g.c", "-o", "g.o"]).status().unwrap();
    assert!(cc.success());
    let object = std::fs::read(dir.0.join("g.o")).unwrap();
    std::fs::write(dir.0.join("m.json"), map(&object, &["function"; 3])).unwrap();
    dir
}
fn profile(dir: &Dir, extra: &[&str]) -> Result<Json, String> {
    let out = Command::new(env!("CARGO_BIN_EXE_atto-profiler"))
        .current_dir(&dir.0)
        .args(["run-native", "m.json", "g.o"])
        .args(extra)
        .output()
        .unwrap();
    if out.status.success() {
        return Ok(parse_json(&out.stdout).unwrap());
    }
    assert!(out.stdout.is_empty(), "a refused run printed a report");
    Err(String::from_utf8_lossy(&out.stderr).into_owned())
}
fn number(value: &Json, name: &str) -> u64 {
    value.get(name).and_then(Json::as_u64).unwrap_or_else(|| panic!("{name} in {value:?}"))
}
/// `(function, entered, normal, exceptional)` in report order.
fn rows(report: &Json) -> Vec<(String, u64, u64, u64)> {
    let functions = report.get("functions").and_then(Json::as_arr).unwrap();
    functions
        .iter()
        .map(|f| {
            let key = f.get("function").and_then(Json::as_str).unwrap().to_owned();
            (key, number(f, "entered"), number(f, "normal"), number(f, "exceptional"))
        })
        .collect()
}

#[test]
fn a_finished_guest_reports_its_calls_most_called_first() {
    let guest = guest("ok", "c[0]=c[1]=1; c[3]=5;c[4]=3;c[5]=2; puts(\"hi\"); *out=9; return 0;");
    let report = profile(&guest, &[]).unwrap();
    let row = |key: &str, a, b, c| (key.to_owned(), a, b, c);
    assert_eq!(rows(&report), [row("f1/0", 5, 3, 2), row("f0/0", 1, 1, 0), row("f2/0", 0, 0, 0)]);
    assert_eq!((number(&report, "result"), number(&report, "never_called")), (9, 1));
    assert_eq!(report.get("precision").and_then(Json::as_str), Some("exact"));
    assert_eq!(report.get("stdout").and_then(Json::as_str), Some("hi\n"));
}

#[test]
fn a_failed_guest_has_no_result_but_keeps_its_counts() {
    let report = profile(&guest("failed", "c[0]=c[2]=1; return 1;"), &[]).unwrap();
    assert_eq!((number(&report, "status"), report.get("result")), (1, Some(&Json::Null)));
    assert_eq!(rows(&report)[0].3, 1);
}

#[test]
fn a_full_counter_makes_the_report_a_lower_bound() {
    let report = profile(&guest("full", "c[0]=c[1]=4294967296; return 0;"), &[]).unwrap();
    assert_eq!(report.get("precision").and_then(Json::as_str), Some("lower_bound"));
    assert_eq!(rows(&report)[0].1, u64::from(u32::MAX));
    let report = profile(&guest("nearly", "c[0]=c[1]=4294967295; return 0;"), &[]).unwrap();
    assert_eq!(report.get("precision").and_then(Json::as_str), Some("exact"));
}

#[test]
fn nothing_is_reported_without_trustworthy_counts() {
    for (name, body, why) in [
        ("lost", "c[0]=2;c[1]=1; return 0;", "inconsistent"),
        ("abort", "c[0]=1; abort();", "did not return"),
        ("exit", "exit(0);", "did not return"),
        ("noisy", "for (;;) puts(\"0123456789012345678901234567890123456789\");", "nothing reported"),
    ] {
        let error = profile(&guest(name, body), &[]).unwrap_err();
        assert!(error.contains(why), "{name}: {error}");
    }
    let guest = guest("identity", "return helper();");
    assert!(profile(&guest, &[]).unwrap_err().contains("cannot link"));
    std::fs::write(guest.0.join("helper.c"), "int helper(void) { return 0; }\n").unwrap();
    profile(&guest, &["--link", "helper.c"]).unwrap();
    assert!(profile(&guest, &["--link"]).unwrap_err().contains("invalid run-native arguments"));
    assert!(profile(&guest, &["--cc", "/no/such/cc"]).unwrap_err().contains("cannot start"));

    let object = std::fs::read(guest.0.join("g.o")).unwrap();
    let with = |text: String| {
        std::fs::write(guest.0.join("m.json"), text).unwrap();
        profile(&guest, &["--link", "helper.c"]).unwrap_err()
    };
    assert!(with(map(b"other", &["function"; 3])).contains("not the object"));
    assert!(with(map(&object, &["function", "region"])).contains("not a profile map"));
    assert!(with(map(&object, &[])).contains("1 to 512 functions"));
    assert!(with(map(&object, &["function"; 3]).replace("cranelift", "java")).contains("does not support"));
}

/// Opt in with ATTO_PROFILER_TEST_CRANELIFT (the compiler) and
/// ATTO_PROFILER_TEST_RUNTIME (`src/main/cpp` in a checkout of atto-source.llvm).
#[test]
#[ignore = "needs the native compiler and runtime"]
fn the_real_compiler_and_runtime_count_calls() {
    let var = |name| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let (compiler, runtime) = (var("ATTO_PROFILER_TEST_CRANELIFT"), var("ATTO_PROFILER_TEST_RUNTIME"));
    let dir = dir("real");
    let source = "define class Parcel as\n  pub let int v = 0;\n  pub constructor(int v) { self.v = v; }\n  pub fnc get(): int { return self.v; }\nend\n\
        fnc sum(int n): int {\n  let int s = 0;\n  for (let int i = 0; i < n; i++) { val p = new Parcel(i); s = s + p.get(); }\n  return s;\n}\n\
        fnc never(): int { return 1; }\npub fnc main(): int { return sum(4) + sum(3); }\n";
    std::fs::write(dir.0.join("p.atto"), source).unwrap();
    let object = Command::new(compiler)
        .current_dir(&dir.0)
        .args(["emit-profile-nominal-object-v1", "p.atto", "p.atto", "m.json"])
        .output()
        .unwrap();
    assert!(object.status.success(), "{}", String::from_utf8_lossy(&object.stderr));
    std::fs::write(dir.0.join("g.o"), object.stdout).unwrap();
    let mut link = Vec::new();
    for name in ["NativeRecordRegion", "NativeIntArrayRegion", "NativeStringRegion"] {
        let object = dir.0.join(format!("{name}.o")).to_str().unwrap().to_owned();
        let source = format!("{runtime}/oreslang/runtime/{name}.c");
        assert!(Command::new("cc").args(["-O1", "-I", &runtime, "-c", &source, "-o", &object]).status().unwrap().success());
        link.extend(["--link".to_owned(), object]);
    }
    let link: Vec<&str> = link.iter().map(String::as_str).collect();
    let report = profile(&dir, &link).unwrap();
    let row = |key: &str, calls| (key.to_owned(), calls, calls, 0);
    assert_eq!(
        rows(&report),
        [row("Parcel.constructor/1", 7), row("Parcel.get/0", 7), row("sum/1", 2), row("main/0", 1), row("never/0", 0)]
    );
    assert_eq!(number(&report, "result"), 9);
}
