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

use atto_profiler::critical_path::{critical_path, Segment};

pub const MAX_TRACE_BYTES: usize = 1024 * 1024;
pub const MAX_SEGMENTS: usize = 100_000;
pub const MAX_DEPTH: usize = 32;
pub const MAX_VALUES: usize = 100_000;

// ---------------------------------------------------------------------------
// Minimal bounded JSON parser (objects, arrays, strings, numbers, literals)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(u64),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Json::Num(n) => Some(*n),
            Json::Float(f) if f.is_finite() && *f >= 0.0 && f.fract() == 0.0 => Some(*f as u64),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    values: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    fn bump(&mut self) -> Option<u8> {
        let b = self.peek();
        if b.is_some() {
            self.pos += 1;
        }
        b
    }
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }
    fn expect(&mut self, b: u8) -> Result<(), String> {
        self.ws();
        if self.bump() == Some(b) {
            Ok(())
        } else {
            Err(format!("expected {:?} at byte {}", b as char, self.pos))
        }
    }
    fn value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > MAX_DEPTH {
            return Err("JSON nesting too deep".into());
        }
        self.values += 1;
        if self.values > MAX_VALUES {
            return Err("JSON value budget exceeded".into());
        }
        self.ws();
        match self.peek() {
            Some(b'{') => {
                self.pos += 1;
                let mut pairs = Vec::new();
                self.ws();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(Json::Obj(pairs));
                }
                loop {
                    let key = self.string()?;
                    self.expect(b':')?;
                    let v = self.value(depth + 1)?;
                    pairs.push((key, v));
                    self.ws();
                    match self.bump() {
                        Some(b',') => {}
                        Some(b'}') => break,
                        _ => return Err("expected ',' or '}' in object".into()),
                    }
                }
                Ok(Json::Obj(pairs))
            }
            Some(b'[') => {
                self.pos += 1;
                let mut items = Vec::new();
                self.ws();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.ws();
                    match self.bump() {
                        Some(b',') => {}
                        Some(b']') => break,
                        _ => return Err("expected ',' or ']' in array".into()),
                    }
                }
                Ok(Json::Arr(items))
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(format!("unexpected byte at {}", self.pos)),
        }
    }
    fn literal(&mut self, lit: &str) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("invalid literal at byte {}", self.pos))
        }
    }
    fn string(&mut self) -> Result<String, String> {
        self.ws();
        if self.bump() != Some(b'"') {
            return Err("expected string".into());
        }
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err("unterminated string".into()),
                Some(b'"') => return Ok(out),
                Some(b'\\') => match self.bump() {
                    Some(b'"') => out.push('"'),
                    Some(b'\\') => out.push('\\'),
                    Some(b'n') => out.push('\n'),
                    Some(b't') => out.push('\t'),
                    Some(b'r') => out.push('\r'),
                    Some(b'u') => {
                        let mut hex = String::new();
                        for _ in 0..4 {
                            hex.push(self.bump().ok_or("bad \\u escape")? as char);
                        }
                        let cp = u32::from_str_radix(&hex, 16).map_err(|_| "bad \\u escape".to_string())?;
                        out.push(char::from_u32(cp).ok_or("bad unicode scalar")?);
                    }
                    _ => return Err("unsupported escape".into()),
                },
                Some(b) if b < 0x20 => return Err("control byte in string".into()),
                Some(b) => out.push(b as char),
            }
        }
    }
    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "bad number".to_string())?;
        if is_float {
            text.parse::<f64>().map(Json::Float).map_err(|_| "bad number".to_string())
        } else {
            text.parse::<u64>().map(Json::Num).map_err(|_| "bad number".to_string())
        }
    }
}

pub fn parse_json(bytes: &[u8]) -> Result<Json, String> {
    if bytes.len() > MAX_TRACE_BYTES {
        return Err(format!("input exceeds {MAX_TRACE_BYTES} bytes"));
    }
    let mut p = Parser { bytes, pos: 0, values: 0 };
    let v = p.value(0)?;
    p.ws();
    if p.pos != bytes.len() {
        return Err("trailing bytes after JSON value".into());
    }
    Ok(v)
}

// ---------------------------------------------------------------------------
// Trace analysis
// ---------------------------------------------------------------------------

pub struct Trace {
    pub complete: bool,
    pub dropped: u64,
    pub segments: Vec<(u64, u64, Vec<u64>)>,
}

pub fn parse_trace(bytes: &[u8]) -> Result<Trace, String> {
    let root = parse_json(bytes)?;
    let complete = root.get("complete").and_then(Json::as_bool).ok_or("missing boolean 'complete'")?;
    let dropped = root.get("dropped").and_then(Json::as_u64).ok_or("missing integer 'dropped'")?;
    let arr = root.get("segments").and_then(Json::as_arr).ok_or("missing array 'segments'")?;
    if arr.len() > MAX_SEGMENTS {
        return Err("segment budget exceeded".into());
    }
    let mut segments = Vec::with_capacity(arr.len());
    for seg in arr {
        let id = seg.get("id").and_then(Json::as_u64).ok_or("segment missing integer 'id'")?;
        let work_ns = seg.get("work_ns").and_then(Json::as_u64).ok_or("segment missing integer 'work_ns'")?;
        let preds = seg.get("predecessors").and_then(Json::as_arr).ok_or("segment missing array 'predecessors'")?;
        let mut predecessors = Vec::with_capacity(preds.len());
        for p in preds {
            predecessors.push(p.as_u64().ok_or("predecessor is not an integer")?);
        }
        segments.push((id, work_ns, predecessors));
    }
    Ok(Trace { complete, dropped, segments })
}

pub fn analyze(trace: &Trace) -> Result<String, String> {
    let segments: Vec<Segment<'_>> = trace
        .segments
        .iter()
        .map(|(id, work_ns, preds)| Segment { id: *id, work_ns: *work_ns, predecessors: preds })
        .collect();
    let path = critical_path(&segments, trace.complete, trace.dropped)
        .map_err(|e| format!("critical_path rejected trace: {e:?}"))?;
    let total: u128 = trace.segments.iter().map(|(_, w, _)| u128::from(*w)).sum();
    let (work_ns, path_json) = match path {
        Some(p) => (
            p.work_ns.to_string(),
            format!("[{}]", p.segments.iter().map(u64::to_string).collect::<Vec<_>>().join(",")),
        ),
        None => ("null".to_string(), "null".to_string()),
    };
    Ok(format!(
        "{{\"complete\":{},\"dropped\":{},\"segment_count\":{},\"total_work_ns\":{},\"critical_path_work_ns\":{},\"critical_path\":{}}}",
        trace.complete, trace.dropped, trace.segments.len(), total, work_ns, path_json
    ))
}

pub fn read_bounded(path: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| format!("{path}: {e}"))?
        .take(MAX_TRACE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() > MAX_TRACE_BYTES {
        return Err(format!("{path} exceeds {MAX_TRACE_BYTES} bytes"));
    }
    Ok(bytes)
}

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

const USAGE: &str = "atto-profiler\n  analyze TRACE.json\n  serve [--port PORT] [--trace TRACE.json]\n  studio\n  mcp\n  --help";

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
