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

/// A CALL_COUNTS_V1 frame.
fn frame(rows: &[[u32; 4]]) -> Vec<u8> {
    let mut bytes = b"ATTOCC01".to_vec();
    bytes.extend((rows.len() as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(1u64.to_le_bytes());
    for (i, [entered, normal, exceptional, saturated]) in rows.iter().enumerate() {
        for word in [i as u32 + 1, *entered, *normal, *exceptional, *saturated] {
            bytes.extend(word.to_le_bytes());
        }
    }
    bytes
}
fn report_calls(dir: &Dir, extra: &[&str]) -> Result<Json, String> {
    let out = Command::new(env!("CARGO_BIN_EXE_atto-profiler"))
        .current_dir(&dir.0)
        .args(["report-calls", "m.json", "counts"])
        .args(extra)
        .output()
        .unwrap();
    match out.status.success() {
        true => Ok(parse_json(&out.stdout).unwrap()),
        false => Err(String::from_utf8_lossy(&out.stderr).into_owned()),
    }
}

#[test]
fn counts_that_a_program_wrote_are_reported_with_the_calls_that_have_not_ended() {
    let dir = dir("written");
    let net = map(b"program", &["function"; 3])
        .replace("atto-source.cranelift", "atto-source.net")
        .replace("test-nominal-object", "csharp-net10.0-nominal-calls");
    std::fs::write(dir.0.join("m.json"), &net).unwrap();
    std::fs::write(dir.0.join("program"), "program").unwrap();
    std::fs::write(dir.0.join("counts"), frame(&[[1, 1, 0, 0], [5, 2, 1, 0], [0, 0, 0, 0]])).unwrap();
    let report = report_calls(&dir, &["--artifact", "program"]).unwrap();
    assert_eq!(rows(&report)[0], ("f1/0".to_owned(), 5, 2, 1));
    let functions = report.get("functions").and_then(Json::as_arr).unwrap();
    assert_eq!(functions.iter().map(|f| number(f, "unfinished")).collect::<Vec<_>>(), [2, 0, 0]);
    for unknown in ["status", "result", "stdout"] {
        assert_eq!(report.get(unknown), Some(&Json::Null), "{unknown}");
    }

    let most = u32::MAX;
    std::fs::write(dir.0.join("counts"), frame(&[[most, 3, 0, 1], [0; 4], [0; 4]])).unwrap();
    let report = report_calls(&dir, &[]).unwrap();
    assert_eq!(report.get("precision").and_then(Json::as_str), Some("lower_bound"));
    let functions = report.get("functions").and_then(Json::as_arr).unwrap();
    assert_eq!(functions[0].get("unfinished"), Some(&Json::Null));

    // More calls ended than began, a clipped end without a clipped start, a lost row.
    for bad in [vec![[1, 1, 1, 0], [0; 4], [0; 4]], vec![[7, most, 0, 1], [0; 4], [0; 4]], vec![[0; 4], [0; 4]]] {
        std::fs::write(dir.0.join("counts"), frame(&bad)).unwrap();
        assert!(report_calls(&dir, &[]).unwrap_err().contains("inconsistent"), "{bad:?}");
    }
    let mut numbered = frame(&[[0; 4]; 3]);
    numbered[24] = 0;
    std::fs::write(dir.0.join("counts"), numbered).unwrap();
    assert!(report_calls(&dir, &[]).unwrap_err().contains("inconsistent"), "rows are numbered from 1");

    std::fs::write(dir.0.join("counts"), frame(&[[0; 4]; 3])).unwrap();
    std::fs::write(dir.0.join("program"), "another").unwrap();
    assert!(report_calls(&dir, &["--artifact", "program"]).unwrap_err().contains("not the object"));
    std::fs::write(dir.0.join("m.json"), net.replace("-calls", "")).unwrap();
    assert!(report_calls(&dir, &[]).unwrap_err().contains("does not support"), "a coverage map");
}

/// A builder that links a small main in the place of the native runtime.
#[test]
fn a_hosted_guest_reports_when_it_exits() {
    let build = "set -e\nmkdir -p \"$2\"\nprintf '#include <stdint.h>\\n#include <stdlib.h>\\nint32_t oreslang_nominal_entry_v1(int64_t *);\\nint main(int n, char **a) { int64_t r = 0; oreslang_nominal_entry_v1(&r); if (n != 4) abort(); exit((int)r); }\\n' > \"$2/main.c\"\ncc \"$2/main.c\" \"$1\" -o \"$2/native-cli\"\n";
    let hosted = |name: &str, body: &str, extra: &[&str]| {
        let guest = guest(name, body);
        std::fs::write(guest.0.join("build.sh"), build).unwrap();
        profile(&guest, &[&["--builder", "build.sh"], extra].concat())
    };
    let body = "c[0]=1; c[3]=5;c[4]=3;c[5]=1; puts(\"hi\"); *out=9; return 0;";
    let report = hosted("hosted", body, &["--", "--carriers", "2"]).unwrap();
    assert_eq!((number(&report, "status"), report.get("result")), (9, Some(&Json::Null)));
    assert_eq!(rows(&report)[0], ("f1/0".to_owned(), 5, 3, 1));
    assert_eq!(report.get("stdout").and_then(Json::as_str), Some("hi\n"));
    assert!(hosted("killed", body, &[]).unwrap_err().contains("left no counts"));
    assert!(hosted("mixed", body, &["--link", "x.c"]).unwrap_err().contains("invalid run-native arguments"));
    assert!(profile(&guest("plain", body), &["--", "x"]).unwrap_err().contains("invalid run-native arguments"));
}

/// Opt in with ATTO_PROFILER_TEST_CRANELIFT and ATTO_PROFILER_TEST_BUILDER
/// (`scripts/build-native-source-cli.sh` in a checkout of atto-source.llvm).
#[test]
#[ignore = "needs the native compiler and runtime"]
fn the_real_compiler_and_runtime_count_the_calls_of_actors() {
    let var = |name| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let dir = dir("actors");
    let source = "define actor Meter as
  state { let int seen = 0; }
  half(int n): int { return Integer.div_trunc(n, 2); }
  susp receive(ActorMail<int> mail): void using state.write {
    val int n = self.half(mail.value);
    self.handle_state(critical-write |s| -> { s.seen = s.seen + n; });
  }
end
susp fnc forever(): int { await process.sleep_async(60000); return 1; }
pub susp fnc main(): int {
  val m = await spawn Meter();
  m.send(2);
  m.send(8);
  val waiting = task<int> { return await forever(); };
  await process.sleep_async(300);
  waiting.cancel();
  return 3;
}
";
    std::fs::write(dir.0.join("p.atto"), source).unwrap();
    let object = Command::new(var("ATTO_PROFILER_TEST_CRANELIFT"))
        .current_dir(&dir.0)
        .args(["emit-profile-nominal-object-v1", "p.atto", "p.atto", "m.json"])
        .output()
        .unwrap();
    assert!(object.status.success(), "{}", String::from_utf8_lossy(&object.stderr));
    std::fs::write(dir.0.join("g.o"), object.stdout).unwrap();
    let report = profile(&dir, &["--builder", &var("ATTO_PROFILER_TEST_BUILDER"), "--", "--carriers", "2"]).unwrap();
    assert_eq!(number(&report, "status"), 3);
    let row = |key: &str, entered, normal| (key.to_owned(), entered, normal, 0);
    assert_eq!(rows(&report), [row("Meter.half/1", 2, 2), row("Meter.receive/1", 2, 2), row("forever/0", 1, 0), row("main/0", 1, 1)]);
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
        fnc sum(int n): int {\n  let int s = 0;\n  for (let int i = 0; i < n; i++) { val p = new Parcel(i); set s <- s + p.get(); }\n  return s;\n}\n\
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
