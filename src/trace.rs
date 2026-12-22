//! Bounded trace parsing and critical-path reporting (std-only).
//! Shared by the CLI, the MCP server, and the SSR web UI.
//!
//! Trace format (JSON, at most 1 MiB):
//!   {"complete": true, "dropped": 0,
//!    "segments": [{"id": 1, "work_ns": 10, "predecessors": []}, ...]}
//!
//! Analysis is the offline weighted-DAG `critical_path` only — not live
//! sampling, not a causal estimate. Inputs must be independently qualified,
//! non-overlapping segments in one clock domain.

use crate::critical_path::{critical_path, Segment};
use std::io::Read;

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
