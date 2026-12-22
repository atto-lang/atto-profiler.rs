#![forbid(unsafe_code)]
mod server;

use atto_profiler::trace::{analyze, parse_trace, read_bounded};
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("atto-profiler-web: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() > 2 {
        return Err("usage: atto-profiler-web [TRACE.json] [PORT]".into());
    }
    let report = match args.first() {
        Some(trace) => {
            let bytes = read_bounded(trace.to_str().ok_or("invalid trace path")?)?;
            analyze(&parse_trace(&bytes)?)?
        }
        None => "{\"complete\":false,\"dropped\":0,\"segment_count\":0,\"total_work_ns\":0,\"critical_path_work_ns\":null,\"critical_path\":null}".to_string(),
    };
    let port = args
        .get(1)
        .map(|p| p.to_str().ok_or("invalid port")?.parse::<u16>().map_err(|_| "invalid port".to_string()))
        .transpose()?
        .unwrap_or(7421);
    server::serve(port, report).await
}
