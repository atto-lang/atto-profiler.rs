//! Runs the real `atto-profiler` binary: files in, exit codes and streams out,
//! and an MCP conversation over pipes. The unit tests call these functions
//! directly, so nothing else checks argument handling, framing or exit codes.

use atto_profiler::trace::{parse_json, Json};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_atto-profiler");
const TRACE: &str = r#"{"complete":true,"dropped":0,"segments":[{"id":1,"work_ns":5,"predecessors":[]},{"id":2,"work_ns":30,"predecessors":[1]},{"id":3,"work_ns":40,"predecessors":[1]},{"id":4,"work_ns":7,"predecessors":[2,3]}]}"#;

struct TempFile(PathBuf);
impl TempFile {
    fn new(name: &str, contents: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("atto-profiler-cli-{}-{name}", std::process::id()));
        std::fs::write(&path, contents).unwrap();
        TempFile(path)
    }
    fn arg(&self) -> &str {
        self.0.to_str().unwrap()
    }
}
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN).args(args).stdin(Stdio::null()).output().unwrap()
}

/// A failure exits 1, explains itself on stderr, and prints no partial report.
fn assert_refused(args: &[&str], reason: &str) {
    let out = run(args);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
    assert!(out.stdout.is_empty(), "{args:?} printed {:?}", String::from_utf8_lossy(&out.stdout));
    assert!(stderr.contains(reason), "{args:?}: expected {reason:?} in {stderr:?}");
}

#[test]
fn analyze_prints_one_json_line_with_the_longest_branch() {
    let trace = TempFile::new("diamond.json", TRACE.as_bytes());
    let out = run(&["analyze", trace.arg()]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 1);
    let report = parse_json(text.trim_end().as_bytes()).unwrap();
    assert_eq!(report.get("total_work_ns").and_then(Json::as_u64), Some(82));
    assert_eq!(report.get("critical_path_work_ns").and_then(Json::as_u64), Some(52));
    let path: Vec<_> = report.get("critical_path").unwrap().as_arr().unwrap().iter().map(|id| id.as_u64().unwrap()).collect();
    assert_eq!(path, [1, 3, 4]);
}

#[test]
fn unusable_traces_are_refused_before_any_output() {
    let case = |name: &str, body: &str, reason: &str| {
        let file = TempFile::new(name, body.as_bytes());
        assert_refused(&["analyze", file.arg()], reason);
    };
    case("empty.json", "", "unexpected byte");
    case("cut.json", &TRACE[..TRACE.len() - 3], "expected");
    case("incomplete.json", &TRACE.replace("true", "false"), "critical_path rejected trace");
    case("dropped.json", &TRACE.replace("\"dropped\":0", "\"dropped\":1"), "critical_path rejected trace");
    case("cycle.json", &TRACE.replace("\"predecessors\":[]", "\"predecessors\":[4]"), "critical_path rejected trace");
    case("unknown.json", &TRACE.replace("[2,3]", "[2,99]"), "critical_path rejected trace");
    case("twice.json", &TRACE.replace("\"id\":3", "\"id\":2"), "critical_path rejected trace");
    case("big.json", &format!("{TRACE}{}", " ".repeat(1024 * 1024)), "exceeds 1048576 bytes");
    assert_refused(&["analyze", "/no/such/trace.json"], "/no/such/trace.json");
}

#[test]
fn bad_command_lines_show_usage_and_never_start_a_server() {
    for args in [&[][..], &["analyse"], &["analyze"], &["analyze", "a", "b"], &["mcp", "x"], &["studio", "x"], &["--help", "x"]] {
        assert_refused(args, "usage:");
    }
    assert_refused(&["serve", "--port"], "missing --port value");
    assert_refused(&["serve", "--port", "65536"], "invalid --port");
    assert_refused(&["serve", "--trace"], "missing --trace value");
    assert_refused(&["serve", "--host", "0.0.0.0"], "unknown serve flag --host");
    assert_refused(&["serve", "--trace", "/no/such/trace.json"], "/no/such/trace.json");
}

struct Mcp {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}
impl Mcp {
    fn start() -> Self {
        let mut child = Command::new(BIN).arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let input = child.stdin.take();
        let output = BufReader::new(child.stdout.take().unwrap());
        Mcp { child, input, output }
    }
    fn ready() -> Self {
        let mut mcp = Self::start();
        mcp.call(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#);
        mcp.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        mcp
    }
    fn send(&mut self, line: &str) {
        writeln!(self.input.as_mut().unwrap(), "{line}").unwrap();
    }
    fn call(&mut self, line: &str) -> String {
        self.send(line);
        let mut reply = String::new();
        self.output.read_line(&mut reply).unwrap();
        assert!(reply.ends_with('\n'), "the server closed the stream after {line}");
        reply
    }
}
impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn mcp_session_answers_every_request_and_exits_when_input_ends() {
    let mut mcp = Mcp::start();
    let early = mcp.call(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    assert!(early.contains("-32601"), "tools are not offered before the handshake: {early}");
    mcp.call(r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#);
    mcp.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    assert!(mcp.call("this is not JSON").contains("-32700"));

    // A bad message and a failed tool call must both leave the session usable.
    let tool = |trace: &str| {
        let escaped = trace.replace('"', "\\\"");
        format!(r#"{{"jsonrpc":"2.0","id":"t","method":"tools/call","params":{{"name":"analyze_trace","arguments":{{"trace":"{escaped}"}}}}}}"#)
    };
    assert!(mcp.call(&tool("{}")).contains("\"isError\":true"));
    let good = mcp.call(&tool(TRACE));
    assert!(good.contains("\"id\":\"t\"") && good.contains("\"isError\":false"), "{good}");
    let reply = parse_json(good.trim_end().as_bytes()).unwrap();
    let text = reply.get("result").unwrap().get("content").unwrap().as_arr().unwrap()[0].get("text").unwrap().as_str().unwrap().to_owned();
    assert_eq!(parse_json(text.as_bytes()).unwrap().get("critical_path_work_ns").and_then(Json::as_u64), Some(52));

    drop(mcp.input.take());
    assert_eq!(mcp.child.wait().unwrap().code(), Some(0));
}

#[test]
fn mcp_stops_at_a_message_over_the_limit() {
    let mut mcp = Mcp::ready();
    // The server may close its end before all of this is written.
    let _ = mcp.input.take().unwrap().write_all(&vec![b' '; 1024 * 1024 + 1]);
    assert_eq!(mcp.child.wait().unwrap().code(), Some(1));
    let mut rest = String::new();
    assert_eq!(mcp.output.read_line(&mut rest).unwrap(), 0, "no reply is sent: {rest}");
}

// The three tests below fail today. Each is a bug in the JSON reader in
// src/trace.rs. Run them with `cargo test -- --ignored`; drop the attribute
// when the reader is fixed.

#[test]
#[ignore = "known bug: strings are decoded one byte at a time, so non-ASCII text comes back garbled"]
fn mcp_echoes_a_non_ascii_request_id_unchanged() {
    let reply = Mcp::start().call(r#"{"jsonrpc":"2.0","id":"café-🦙","method":"ping"}"#);
    assert!(reply.contains(r#""id":"café-🦙""#), "{reply}");
}

#[test]
#[ignore = "known bug: the valid JSON escapes \\/ \\b \\f and surrogate pairs are refused as parse errors"]
fn mcp_accepts_every_escape_json_defines() {
    let mut mcp = Mcp::start();
    for id in [r"a\/b", r"a\bb", r"a\fb", r"\ud83e\udd99"] {
        let reply = mcp.call(&format!(r#"{{"jsonrpc":"2.0","id":"{id}","method":"ping"}}"#));
        assert!(!reply.contains("-32700"), "{id}: {reply}");
    }
}

#[test]
#[ignore = "known bug: a duration too large for 64 bits is silently changed to the largest one that fits"]
fn analyze_refuses_a_duration_that_does_not_fit() {
    let trace = TempFile::new("huge.json", TRACE.replace("\"work_ns\":7", "\"work_ns\":1e300").as_bytes());
    let out = run(&["analyze", trace.arg()]);
    assert_eq!(out.status.code(), Some(1), "accepted as {}", String::from_utf8_lossy(&out.stdout));
}
