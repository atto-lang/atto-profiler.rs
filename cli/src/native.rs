//! `atto-profiler run-native MAP.json OBJECT [--link FILE]... [--cc CC]`
//!
//! Links one object of `orescranelift emit-profile-nominal-object-v1` with a
//! small C host, runs it once, and reports how often each function was called
//! and how the calls ended. Reports nothing when the object is not the one the
//! map describes, or the guest does not return to the host. Guests are not
//! sandboxed.

use atto_profiler::call_counts::{decode_frame, Binding, Row, FRAME_HEADER, FRAME_ROW, MAX_SITES};
use atto_profiler::evidence::BuildIdentity;
use atto_profiler::trace::{parse_json, read_bounded, Json};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const HOST: &str = include_str!("../native-host.c");
const MAX_OBJECT: u64 = 128 * 1024 * 1024;
const MAX_OUTPUT: u64 = 1024 * 1024;
const LINK_DEADLINE: Duration = Duration::from_secs(60);
/// macOS can take many seconds to check a program before its first run.
const RUN_DEADLINE: Duration = Duration::from_secs(60);

fn random() -> Result<[u8; 16], String> {
    let mut id = [0; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut id))
        .map_err(|e| format!("no random run identity: {e}"))?;
    Ok(id)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A folder only this user can open, removed at the end.
struct PrivateDir(PathBuf);
impl PrivateDir {
    fn create() -> Result<Self, String> {
        use std::os::unix::fs::DirBuilderExt;
        let path = std::env::temp_dir().join(format!("atto-profiler-{}", hex(&random()?)));
        std::fs::DirBuilder::new().mode(0o700).create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self(path))
    }
}
impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `command` and returns its status, standard output and standard error.
fn finish(mut command: Command, limit: Duration, what: &str) -> Result<(ExitStatus, String, String), String> {
    let deadline = Instant::now() + limit;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {what}: {e}"))?;
    // One byte more than allowed shows that there was too much. Closing the
    // pipe then ends a process that writes on.
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.map_or(Ok(0), |p| p.take(MAX_OUTPUT + 1).read_to_end(&mut bytes)).map(|_| bytes)
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as _));
    let err = read(child.stderr.take().map(|p| Box::new(p) as _));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) if out.is_finished() && err.is_finished() => break status,
            Ok(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(2)),
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match other {
                    Err(e) => format!("cannot wait for {what}: {e}"),
                    Ok(_) => format!("{what} ran out of time; nothing reported"),
                });
            }
        }
    };
    let text = |thread: std::thread::JoinHandle<std::io::Result<Vec<u8>>>| match thread.join() {
        Ok(Ok(bytes)) if bytes.len() as u64 <= MAX_OUTPUT => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        _ => Err(format!("{what} wrote too much output; nothing reported")),
    };
    Ok((status, text(out)?, text(err)?))
}

struct Function {
    key: String,
    file: String,
    line: u64,
    column: u64,
}

struct Map {
    build: BuildIdentity,
    functions: Vec<Function>,
}

fn digest(value: Option<&Json>) -> Option<[u8; 32]> {
    let text = value?.as_str()?;
    let text = text.strip_prefix("sha256:").unwrap_or(text);
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn parse_map(bytes: &[u8]) -> Result<Map, String> {
    let json = parse_json(bytes)?;
    if json.get("version").and_then(Json::as_u64) != Some(1) {
        return Err("unsupported profile map version".into());
    }
    let build = json.get("build").ok_or("the map has no build identity")?;
    let text = |name: &str| build.get(name).and_then(Json::as_str).unwrap_or("");
    let (backend, target) = (text("backend"), text("target"));
    if backend != "atto-source.cranelift" || !target.ends_with("-nominal-object") {
        return Err(format!("run-native does not support maps from {backend} for {target}"));
    }
    let id = |name: &str| digest(build.get(name)).ok_or(format!("the map has no valid {name}"));
    let mut names = Sha256::new();
    let mut functions = Vec::new();
    for site in json.get("sites").and_then(Json::as_arr).ok_or("the map has no sites")? {
        let text = |name: &str| site.get(name).and_then(Json::as_str).map(str::to_owned);
        let number = |name: &str| site.get(name).and_then(Json::as_u64);
        if text("kind").as_deref() != Some("function") {
            return Err("not a profile map: it has sites that are not functions".into());
        }
        let function = (|| {
            Some(Function { key: text("symbol")?, file: text("file")?, line: number("line")?, column: number("column")? })
        })()
        .ok_or("a site of the map is incomplete")?;
        names.update(text("semantic_id").ok_or("a site of the map has no identity")?);
        names.update([0]);
        functions.push(function);
    }
    if functions.is_empty() || functions.len() > MAX_SITES {
        return Err(format!("a profile map has 1 to {MAX_SITES} functions, not {}", functions.len()));
    }
    let build = BuildIdentity {
        source_tree: id("source_tree")?,
        compiler: id("compiler_sha256")?,
        configuration: id("config_sha256")?,
        artifact: id("artifact_sha256")?,
        semantic_manifest: names.finalize().into(),
        profile_map: Sha256::digest(bytes).into(),
        target: Sha256::digest(target).into(),
    };
    Ok(Map { build, functions })
}

fn word(bytes: &[u8]) -> i64 {
    i64::from_le_bytes(bytes.try_into().expect("eight bytes"))
}

pub fn run(map: &str, object: &str, link: &[String], cc: &str) -> Result<String, String> {
    let map = parse_map(&read_bounded(map)?)?;
    let mut bytes = Vec::new();
    std::fs::File::open(object)
        .and_then(|f| f.take(MAX_OBJECT + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{object}: {e}"))?;
    let got: [u8; 32] = Sha256::digest(&bytes).into();
    if got != map.build.artifact {
        return Err(format!("{object} is not the object that the map describes"));
    }
    let dir = PrivateDir::create()?;
    let file = |name: &str| dir.0.join(name);
    let write = |path: &Path, bytes: &[u8]| std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()));
    let (host, guest, program, counts) = (file("host.c"), file("guest.o"), file("guest"), file("counts"));
    write(&host, HOST.as_bytes())?;
    write(&guest, &bytes)?;

    let sites = map.functions.len();
    let mut linker = Command::new(cc);
    linker.arg("-O1").arg(format!("-DATTO_PROFILER_FUNCTIONS={sites}")).arg(&host).arg(&guest);
    linker.args(link).arg("-o").arg(&program).args(["-pthread", "-lm"]);
    let (status, _, why) = finish(linker, LINK_DEADLINE, "the linker")?;
    if !status.success() {
        let why: String = why.chars().take(2000).collect();
        return Err(format!("cannot link the guest; nothing reported:\n{why}"));
    }
    let mut command = Command::new(&program);
    command.current_dir(&dir.0).env("ATTO_PROFILER_OUT", &counts);
    let (status, stdout, _) = finish(command, RUN_DEADLINE, "the guest")?;
    // The host creates the file first and fills it when the guest returns.
    let raw = std::fs::read(&counts).unwrap_or_default();
    if !status.success() || raw.len() != 16 + FRAME_HEADER + sites * FRAME_ROW {
        return Err(format!("the guest did not return ({status}); nothing reported"));
    }
    let id = random()?;
    let binding = Binding { build: map.build, run: id, instance: id };
    let mut rows = [Row { site: 0, entered: 0, normal: 0, exceptional: 0, saturated: false }; MAX_SITES];
    let snapshot = decode_frame(&raw[16..], binding, &binding, sites, &mut rows)
        .map_err(|e| format!("the call counts are inconsistent ({e:?}); nothing reported"))?;
    Ok(report(&map.functions, snapshot.rows, word(&raw[..8]), word(&raw[8..16]), &stdout))
}

/// Most called first; equal counts keep the order of the map.
fn report(functions: &[Function], rows: &[Row], status: i64, result: i64, stdout: &str) -> String {
    let text = |s: &str| format!("\"{}\"", crate::json_escape(s));
    let mut order: Vec<_> = functions.iter().zip(rows).collect();
    order.sort_by_key(|(_, row)| std::cmp::Reverse(row.entered));
    let listed: Vec<String> = order
        .iter()
        .map(|(f, row)| {
            format!(
                r#"{{"function":{},"file":{},"line":{},"column":{},"entered":{},"normal":{},"exceptional":{},"saturated":{}}}"#,
                text(&f.key), text(&f.file), f.line, f.column, row.entered, row.normal, row.exceptional, row.saturated
            )
        })
        .collect();
    let precision = if rows.iter().any(|row| row.saturated) { "lower_bound" } else { "exact" };
    let result = if status == 0 { result.to_string() } else { "null".into() };
    format!(
        r#"{{"schema":"atto-profiler.calls.v1","status":{status},"result":{result},"precision":"{precision}","never_called":{},"functions":[{}],"stdout":{}}}"#,
        rows.iter().filter(|row| row.entered == 0).count(),
        listed.join(","),
        text(stdout)
    )
}
