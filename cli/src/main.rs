//! `atto-profiler` CLI: bounded trace analysis, a loopback web UI, and an
//! Atto Studio descriptor. Std-only; no network except loopback `serve`.
//!
//! Trace format (JSON, at most 1 MiB):
//!   {"complete": true, "dropped": 0,
//!    "segments": [{"id": 1, "work_ns": 10, "predecessors": []}, ...]}
//!
//! Analysis is the library's offline weighted-DAG `critical_path` only —
//! not live sampling, not a causal estimate. Inputs must be independently
//! qualified, non-overlapping segments in one clock domain.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

#[cfg(unix)]
mod native;

pub use atto_profiler::trace::{analyze, parse_json, parse_trace, read_bounded, Json, Trace, MAX_TRACE_BYTES};

// ---------------------------------------------------------------------------
// Atto Studio descriptor (bounded, validated; native tool, not a Wasm ext)
// ---------------------------------------------------------------------------

pub fn studio_descriptor() -> String {
    // Ids follow the studio protocol rules: lowercase, dot-separated, bounded.
    r#"{"id":"atto.profiler","version":"0.1.0","protocol_version":"1.0","kind":"native_tool","capabilities":["critical_path","trace_analysis"],"commands":[{"id":"profiler.analyze","title":"Analyze profiler trace"},{"id":"profiler.serve","title":"Serve profiler web UI"}],"permissions":[{"kind":"fs_read","path_glob":"**/*.json"},{"kind":"ui_notify"}],"limits":{"max_trace_bytes":1048576,"max_segments":100000}}"#.to_string()
}

// ---------------------------------------------------------------------------
// Loopback web UI
// ---------------------------------------------------------------------------

const PAGE: &str = r#"<!doctype html><meta charset=utf-8><title>Atto Profiler</title>
<h1>Atto Profiler</h1><p>Offline critical-path analysis of a bounded trace. Not live sampling.</p>
<pre id=out>loading…</pre>
<script>
const token = new URLSearchParams(location.hash.slice(1)).get('token') || '';
fetch('/api/report', {headers: {'x-atto-profiler-token': token}})
  .then(r => r.text()).then(t => document.getElementById('out').textContent = t)
  .catch(e => document.getElementById('out').textContent = 'error: ' + e);
</script>"#;

fn random_token() -> String {
    let mut buf = [0u8; 16];
    let ok = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)).is_ok();
    if !ok {
        let seed = format!("{:?}{}{:p}", std::time::SystemTime::now(), std::process::id(), &buf);
        for (i, b) in buf.iter_mut().enumerate() {
            *b = seed.as_bytes()[i % seed.len()];
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn respond(stream: &TcpStream, code: &str, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    let mut s = stream;
    write!(
        s,
        "HTTP/1.1 {code}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)
}

fn handle(state: &Arc<(String, String)>, stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut r = BufReader::new(&stream);
    let mut line = String::new();
    if r.read_line(&mut line)? == 0 {
        return Ok(());
    }
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let mut headers: Vec<(String, String)> = Vec::new();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
        if headers.len() > 64 {
            return respond(&stream, "431 Request Header Fields Too Large", "text/plain", b"too many headers");
        }
    }
    let host = headers.iter().find(|(k, _)| k == "host").map(|(_, v)| v.as_str()).unwrap_or("");
    let host_name = host.rsplit_once(':').map_or(host, |(h, _)| h);
    if !matches!(host_name, "127.0.0.1" | "localhost" | "[::1]") {
        return respond(&stream, "403 Forbidden", "text/plain", b"loopback Host required");
    }
    if method == "GET" && (path == "/" || path == "/index.html") {
        return respond(&stream, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes());
    }
    if method == "GET" && path == "/api/report" {
        let token = headers.iter().find(|(k, _)| k == "x-atto-profiler-token").map(|(_, v)| v.as_str());
        if token != Some(state.0.as_str()) {
            return respond(&stream, "401 Unauthorized", "application/json", br#"{"error":"missing or bad token"}"#);
        }
        return respond(&stream, "200 OK", "application/json", state.1.as_bytes());
    }
    respond(&stream, "404 Not Found", "text/plain", b"not found")
}

pub fn serve(port: u16, report: String) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("bind 127.0.0.1:{port}: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let state = Arc::new((random_token(), report));
    eprintln!("atto-profiler: http://{addr}/#token={}", state.0);
    for stream in listener.incoming().flatten() {
        let st = state.clone();
        std::thread::spawn(move || {
            let _ = handle(&st, stream);
        });
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// MCP server (stdio JSON-RPC, for Atto Studio hosts via atto-studio-mcp)
// ---------------------------------------------------------------------------
// Tool names/descriptions/schemas stay within atto-studio-mcp bounds:
// names <= 64 bytes, descriptions <= 8 KiB, schemas <= 64 KiB, JSON
// depth <= 16, <= 4096 nodes, <= 256 tools. Protocol versions negotiated
// are the ones atto-studio-mcp supports: 2025-06-18 and 2024-11-05.

pub const MAX_MCP_LINE_BYTES: usize = 1024 * 1024;

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn mcp_tools() -> String {
    r#"[{"name":"analyze_trace","description":"Analyze a bounded profiler trace (JSON, at most 1 MiB) and return its offline critical-path report. Incomplete or dropped traces are rejected.","inputSchema":{"type":"object","properties":{"trace":{"type":"string","maxLength":1048576}},"required":["trace"],"additionalProperties":false}},{"name":"studio_descriptor","description":"Return the Atto Studio native-tool descriptor (protocol 1.0) for atto.profiler.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}}]"#.to_string()
}

fn mcp_error(id: &str, code: i32, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{code},\"message\":\"{}\"}}}}",
        json_escape(message)
    )
}

fn mcp_result(id: &str, result: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}")
}

fn mcp_id(v: &Json) -> String {
    match v.get("id") {
        Some(Json::Str(s)) => format!("\"{}\"", json_escape(s)),
        Some(Json::Num(n)) => n.to_string(),
        Some(Json::Float(f)) => f.to_string(),
        _ => "null".to_string(),
    }
}

/// Pure MCP dispatch for tests. `state`: 0 uninitialized, 1 initialized,
/// 2 ready (after `notifications/initialized`).
pub fn mcp_handle(line: &[u8], state: &mut u8) -> Option<String> {
    if line.len() > MAX_MCP_LINE_BYTES {
        return Some(mcp_error("null", -32600, "MCP message exceeds 1 MiB"));
    }
    let v = match parse_json(line) {
        Ok(v) => v,
        Err(_) => return Some(mcp_error("null", -32700, "parse error")),
    };
    if v.get("jsonrpc").and_then(Json::as_str) != Some("2.0") {
        return Some(mcp_error(&mcp_id(&v), -32600, "invalid request"));
    }
    let method = v.get("method").and_then(Json::as_str).unwrap_or("");
    let has_id = v.get("id").is_some();
    if !has_id {
        if method == "notifications/initialized" && *state == 1 {
            *state = 2;
        }
        return None;
    }
    let id = mcp_id(&v);
    let result = match method {
        "initialize" if *state == 0 => {
            let requested = v
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Json::as_str);
            let version = match requested {
                Some("2025-06-18") | Some("2024-11-05") => requested.unwrap(),
                _ => "2025-06-18",
            };
            *state = 1;
            format!(
                "{{\"protocolVersion\":\"{version}\",\"capabilities\":{{\"tools\":{{}}}},\"serverInfo\":{{\"name\":\"atto-profiler\",\"version\":\"0.1.0\"}}}}"
            )
        }
        "ping" => "{}".to_string(),
        "tools/list" if *state == 2 => format!("{{\"tools\":{}}}", mcp_tools()),
        "tools/call" if *state == 2 => {
            let name = v
                .get("params")
                .and_then(|p| p.get("name"))
                .and_then(Json::as_str)
                .unwrap_or("");
            let args = v.get("params").and_then(|p| p.get("arguments"));
            let (text, is_error) = match name {
                "analyze_trace" => {
                    match args.and_then(|a| a.get("trace")).and_then(Json::as_str) {
                        Some(trace) => match parse_trace(trace.as_bytes()).and_then(|t| analyze(&t)) {
                            Ok(report) => (report, false),
                            Err(e) => (e, true),
                        },
                        None => ("missing string argument 'trace'".to_string(), true),
                    }
                }
                "studio_descriptor" => (studio_descriptor(), false),
                _ => (format!("unknown tool {name}"), true),
            };
            format!(
                "{{\"content\":[{{\"type\":\"text\",\"text\":\"{}\"}}],\"isError\":{}}}",
                json_escape(&text),
                is_error
            )
        }
        _ => return Some(mcp_error(&id, -32601, "unsupported method or not initialized")),
    };
    Some(mcp_result(&id, &result))
}

pub fn mcp_serve() -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = std::io::stdout().lock();
    let mut state = 0u8;
    loop {
        let mut line = Vec::new();
        let n = (&mut input)
            .take(MAX_MCP_LINE_BYTES as u64 + 1)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if n > MAX_MCP_LINE_BYTES {
            return Err("MCP message exceeds 1 MiB".into());
        }
        if let Some(reply) = mcp_handle(&line, &mut state) {
            writeln!(out, "{reply}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

const USAGE: &str = "atto-profiler\n  analyze TRACE.json\n  run-native MAP.json OBJECT [--link FILE]... [--cc CC]\n  run-native MAP.json OBJECT --builder SCRIPT [--cc CC] [-- RUNTIME_ARGUMENT...]\n  report-calls MAP.json COUNTS [--artifact FILE]\n  serve [--port PORT] [--trace TRACE.json]\n  studio\n  mcp\n  --help";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result: Result<(), String> = (|| {
        match args.first().map(String::as_str) {
            Some("--help") | Some("-h") | Some("help") if args.len() == 1 => {
                println!("{USAGE}");
                Ok(())
            }
            Some("analyze") if args.len() == 2 => {
                let trace = parse_trace(&read_bounded(&args[1])?)?;
                println!("{}", analyze(&trace)?);
                Ok(())
            }
            #[cfg(unix)]
            Some("run-native") if args.len() >= 3 => {
                let (mut link, mut cc, mut builder) = (Vec::new(), "cc", None);
                let end = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
                let runtime = args.get(end + 1..).unwrap_or_default();
                for pair in args.get(3..end).unwrap_or_default().chunks(2) {
                    match pair {
                        [flag, file] if flag == "--link" => link.push(file.clone()),
                        [flag, compiler] if flag == "--cc" => cc = compiler,
                        [flag, script] if flag == "--builder" => builder = Some(script),
                        _ => return Err(format!("invalid run-native arguments\n{USAGE}")),
                    }
                }
                let report = match builder {
                    Some(script) if link.is_empty() => native::run_hosted(&args[1], &args[2], script, cc, runtime)?,
                    None if end == args.len() => native::run(&args[1], &args[2], &link, cc)?,
                    _ => return Err(format!("invalid run-native arguments\n{USAGE}")),
                };
                println!("{report}");
                Ok(())
            }
            #[cfg(unix)]
            Some("report-calls") if args.len() == 3 || args.len() == 5 && args[3] == "--artifact" => {
                println!("{}", native::report_calls(&args[1], &args[2], args.get(4).map(String::as_str))?);
                Ok(())
            }
            Some("studio") if args.len() == 1 => {
                println!("{}", studio_descriptor());
                Ok(())
            }
            Some("mcp") if args.len() == 1 => mcp_serve(),
            Some("serve") => {
                let mut port = 7421u16;
                let mut trace_path: Option<String> = None;
                let mut i = 1;
                while i < args.len() {
                    match args[i].as_str() {
                        "--port" => {
                            port = args.get(i + 1).ok_or("missing --port value")?.parse().map_err(|_| "invalid --port".to_string())?;
                            i += 2;
                        }
                        "--trace" => {
                            trace_path = Some(args.get(i + 1).ok_or("missing --trace value")?.clone());
                            i += 2;
                        }
                        other => return Err(format!("unknown serve flag {other}\n{USAGE}")),
                    }
                }
                let report = match trace_path {
                    Some(p) => analyze(&parse_trace(&read_bounded(&p)?)?)?,
                    None => "{\"complete\":false,\"dropped\":0,\"segment_count\":0,\"total_work_ns\":0,\"critical_path_work_ns\":null,\"critical_path\":null}".to_string(),
                };
                serve(port, report)
            }
            _ => Err(format!("usage:\n{USAGE}")),
        }
    })();
    if let Err(e) = result {
        eprintln!("atto-profiler: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACE: &[u8] = br#"{"complete":true,"dropped":0,"segments":[
        {"id":1,"work_ns":10,"predecessors":[]},
        {"id":2,"work_ns":5,"predecessors":[1]},
        {"id":3,"work_ns":20,"predecessors":[1]}]}"#;

    #[test]
    fn analyze_picks_heaviest_chain() {
        let report = analyze(&parse_trace(TRACE).unwrap()).unwrap();
        assert!(report.contains("\"critical_path_work_ns\":30"), "{report}");
        assert!(report.contains("\"critical_path\":[1,3]"), "{report}");
    }

    #[test]
    fn incomplete_or_dropped_traces_fail_closed() {
        let bad = br#"{"complete":false,"dropped":0,"segments":[]}"#;
        assert!(analyze(&parse_trace(bad).unwrap()).is_err());
        let dropped = br#"{"complete":true,"dropped":1,"segments":[]}"#;
        assert!(analyze(&parse_trace(dropped).unwrap()).is_err());
    }

    #[test]
    fn parser_rejects_trailing_and_deep_input() {
        assert!(parse_json(b"{} extra").is_err());
        let deep = format!("{}1{}", "[".repeat(40), "]".repeat(40));
        assert!(parse_json(deep.as_bytes()).is_err());
        assert!(parse_json(&vec![b' '; MAX_TRACE_BYTES + 1]).is_err());
    }

    #[test]
    fn mcp_handshake_negotiates_supported_versions() {
        let mut state = 0u8;
        let reply = mcp_handle(
            br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
            &mut state,
        )
        .unwrap();
        assert!(reply.contains("\"protocolVersion\":\"2024-11-05\""), "{reply}");
        assert_eq!(state, 1);
        // tools/list is gated until notifications/initialized.
        assert!(mcp_handle(br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, &mut state)
            .unwrap()
            .contains("-32601"));
        assert!(mcp_handle(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, &mut state).is_none());
        assert_eq!(state, 2);
        let tools = mcp_handle(br#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#, &mut state).unwrap();
        assert!(tools.contains("\"name\":\"analyze_trace\""), "{tools}");
        assert!(tools.contains("\"name\":\"studio_descriptor\""), "{tools}");
    }

    #[test]
    fn mcp_analyze_trace_round_trip() {
        let mut state = 2u8;
        let req = format!(
            r#"{{"jsonrpc":"2.0","id":"x","method":"tools/call","params":{{"name":"analyze_trace","arguments":{{"trace":{}}}}}}}"#,
            serde_json_escape(std::str::from_utf8(TRACE).unwrap())
        );
        let reply = mcp_handle(req.as_bytes(), &mut state).unwrap();
        assert!(reply.contains("\\\"critical_path_work_ns\\\":30"), "{reply}");
        assert!(reply.contains("\"isError\":false"), "{reply}");
    }

    fn serde_json_escape(s: &str) -> String {
        format!("\"{}\"", json_escape(s))
    }

    #[test]
    fn studio_descriptor_is_bounded_json() {
        let d = parse_json(studio_descriptor().as_bytes()).unwrap();
        assert_eq!(d.get("id").and_then(Json::as_str), Some("atto.profiler"));
        assert_eq!(d.get("protocol_version").and_then(Json::as_str), Some("1.0"));
    }
}
