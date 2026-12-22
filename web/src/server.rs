//! Loopback-only SSR web UI for the profiler, rendered with maud.
//! Not MCP Streamable HTTP. The report page is server-rendered from the
//! library's offline critical-path analysis; `/api/report` stays
//! token-gated. The token is printed only to the operator's terminal.

#![forbid(unsafe_code)]
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use maud::{html, Markup};
use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tokio::sync::Semaphore;

use atto_profiler::trace::{analyze, parse_trace, MAX_TRACE_BYTES};

struct App {
    host: String,
    origin: String,
    bearer: String,
    report: String,
    slots: Arc<Semaphore>,
}

const MAX_RESPONSE: usize = 256 * 1024;
const CSP: &str = "default-src 'none'; style-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

fn one<'a>(h: &'a HeaderMap, name: header::HeaderName) -> Option<&'a str> {
    let mut it = h.get_all(name).iter();
    let v = it.next()?.to_str().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some(v)
}

/// Length-independent constant-time comparison.
fn same_secret(a: &str, b: &str) -> bool {
    let mut diff: u64 = (a.len() ^ b.len()) as u64;
    for i in 0..a.len().max(b.len()) {
        let x = a.as_bytes().get(i).copied().unwrap_or(0) as u64;
        let y = b.as_bytes().get(i).copied().unwrap_or(0) as u64;
        diff |= x ^ y;
    }
    diff == 0
}

fn authorize(a: &App, req: &Request) -> Result<(), StatusCode> {
    let h = req.headers();
    if one(h, header::HOST) != Some(a.host.as_str()) || req.uri().query().is_some() {
        return Err(StatusCode::BAD_REQUEST);
    }
    if h.contains_key(header::ORIGIN) && one(h, header::ORIGIN) != Some(a.origin.as_str()) {
        return Err(StatusCode::FORBIDDEN);
    }
    if req.uri().path().starts_with("/api/") {
        if req.method() == Method::POST && one(h, header::ORIGIN) != Some(a.origin.as_str()) {
            return Err(StatusCode::FORBIDDEN);
        }
        let ok = one(h, header::AUTHORIZATION)
            .is_some_and(|x| same_secret(x, &a.bearer))
            || one(h, header::HeaderName::from_static("x-atto-profiler-token"))
                .is_some_and(|x| same_secret(x, &a.bearer.trim_start_matches("Bearer ")));
        if !ok {
            return Err(StatusCode::UNAUTHORIZED);
        }
    }
    Ok(())
}

async fn guard(State(a): State<Arc<App>>, req: Request, next: Next) -> Response {
    let mut r = match authorize(&a, &req) {
        Ok(()) => next.run(req).await,
        Err(e) => e.into_response(),
    };
    let h = r.headers_mut();
    for (k, v) in [
        ("content-security-policy", CSP),
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("x-frame-options", "DENY"),
        ("cross-origin-resource-policy", "same-origin"),
    ] {
        h.insert(header::HeaderName::from_static(k), HeaderValue::from_static(v));
    }
    r
}

fn html_response(markup: Markup) -> Response {
    let body: String = markup.into_string();
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response()
}

async fn style() -> Response {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], CSS).into_response()
}

const CSS: &str = "body{font-family:system-ui,sans-serif;max-width:48rem;margin:2rem auto;padding:0 1rem;line-height:1.5}table{border-collapse:collapse}td,th{border:1px solid #ccc;padding:.35rem .6rem;text-align:left}pre{background:#f4f4f4;padding:1rem;overflow:auto}textarea{width:100%;min-height:10rem;font-family:ui-monospace,monospace}";

fn page(title: &str, body: Markup) -> Markup {
    html! {
        (maud::DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (title) }
                link rel="stylesheet" href="/style.css";
            }
            body {
                h1 { (title) }
                (body)
            }
        }
    }
}

fn report_value(report: &str) -> Value {
    serde_json::from_str(report).unwrap_or(Value::Null)
}

fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}

fn render_report(report: &str) -> Markup {
    let v = report_value(report);
    let path = field(&v, "critical_path");
    let path_items: Vec<String> = match path {
        Value::Array(a) => a.iter().filter_map(Value::as_u64).map(|n| n.to_string()).collect(),
        _ => Vec::new(),
    };
    html! {
        p { "Offline critical-path analysis of a bounded trace. Not live sampling." }
        table {
            tr { th { "complete" } td { (field(&v, "complete").to_string()) } }
            tr { th { "dropped" } td { (field(&v, "dropped").to_string()) } }
            tr { th { "segment_count" } td { (field(&v, "segment_count").to_string()) } }
            tr { th { "total_work_ns" } td { (field(&v, "total_work_ns").to_string()) } }
            tr { th { "critical_path_work_ns" } td { (field(&v, "critical_path_work_ns").to_string()) } }
        }
        @if !path_items.is_empty() {
            p { "Critical path: " @for id in path_items { span { (id) } " → " } }
        } @else {
            p { "No critical path." }
        }
        h2 { "Raw report" }
        pre { (report) }
    }
}

async fn index(State(a): State<Arc<App>>) -> Response {
    let body = html! {
        (render_report(&a.report))
        h2 { "Analyze a trace" }
        p { "Paste a bounded trace (JSON, at most 1 MiB) and submit. The result is rendered server-side." }
        form method="post" action="/analyze" {
            label for="trace" { "Trace JSON" }
            textarea id="trace" name="trace" required="required" {}
            button type="submit" { "Analyze" }
        }
    };
    html_response(page("Atto Profiler", body))
}

async fn analyze_form(State(a): State<Arc<App>>, body: Body) -> Response {
    let permit = match a.slots.clone().try_acquire_owned() {
        Ok(p) => p,
        Err(_) => return StatusCode::TOO_MANY_REQUESTS.into_response(),
    };
    let bytes = match axum::body::to_bytes(body, MAX_TRACE_BYTES + 1).await {
        Ok(b) if b.len() <= MAX_TRACE_BYTES => b,
        Ok(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
        Err(_) => return StatusCode::BAD_REQUEST.into_response(),
    };
    // Accept either a raw JSON body or a form field named `trace`.
    let trace_bytes: Vec<u8> = if bytes.starts_with(b"{") {
        bytes.to_vec()
    } else {
        let text = String::from_utf8_lossy(&bytes);
        let mut found: Option<String> = None;
        for pair in text.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if url_decode(k) == "trace" {
                    found = Some(url_decode(v));
                }
            }
        }
        match found {
            Some(t) => t.into_bytes(),
            None => return StatusCode::BAD_REQUEST.into_response(),
        }
    };
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        parse_trace(&trace_bytes).and_then(|t| analyze(&t))
    });
    match tokio::time::timeout(Duration::from_secs(10), task).await {
        Ok(Ok(Ok(report))) => {
            let body = html! {
                (render_report(&report))
                p { a href="/" { "← Back" } }
            };
            html_response(page("Atto Profiler — result", body))
        }
        Ok(Ok(Err(e))) => {
            let body = html! {
                p { "Trace rejected: " (e) }
                p { a href="/" { "← Back" } }
            };
            html_response(page("Atto Profiler — rejected", body))
        }
        Ok(Ok(_)) | Ok(Err(_)) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        Err(_) => StatusCode::GATEWAY_TIMEOUT.into_response(),
    }
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(n) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(n);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn api_report(State(a): State<Arc<App>>) -> Response {
    if a.report.len() > MAX_RESPONSE {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    ([(header::CONTENT_TYPE, "application/json")], a.report.clone()).into_response()
}

pub async fn serve(port: u16, report: String) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| e.to_string())?;
    let host = listener.local_addr().map_err(|e| e.to_string())?.to_string();
    let origin = format!("http://{host}");
    let mut random = [0u8; 32];
    getrandom::getrandom(&mut random).map_err(|e| e.to_string())?;
    let secret: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let a = Arc::new(App {
        host,
        origin: origin.clone(),
        bearer: format!("Bearer {secret}"),
        report,
        slots: Arc::new(Semaphore::new(1)),
    });
    let app = Router::new()
        .route("/", get(index))
        .route("/style.css", get(style))
        .route("/analyze", post(analyze_form))
        .route("/api/report", get(api_report))
        .layer(DefaultBodyLimit::max(MAX_TRACE_BYTES + 1))
        .with_state(a.clone())
        .layer(middleware::from_fn_with_state(a, guard));
    // Token only on the local operator terminal; never in an HTTP query.
    eprintln!("Open {origin}/ — /api/report requires header: Authorization: Bearer {secret}");
    axum::serve(listener, app).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        App {
            host: "127.0.0.1:7421".into(),
            origin: "http://127.0.0.1:7421".into(),
            bearer: "Bearer session".into(),
            report: "{\"complete\":true,\"dropped\":0,\"segment_count\":3,\"total_work_ns\":35,\"critical_path_work_ns\":30,\"critical_path\":[1,3]}".into(),
            slots: Arc::new(Semaphore::new(1)),
        }
    }

    #[test]
    fn same_secret_is_length_independent() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd"));
        assert!(!same_secret("abc", "ab"));
        assert!(!same_secret("ab", "abc"));
        assert!(!same_secret("", "a"));
    }

    #[test]
    fn authorize_matrix() {
        let a = test_app();
        let mk = |method: Method, uri: &str, headers: &[(&str, &str)]| {
            let mut b = axum::http::Request::builder().method(method).uri(uri);
            for (k, v) in headers {
                b = b.header(*k, *v);
            }
            b.body(Body::empty()).unwrap()
        };
        // Public page: correct Host, no query.
        assert!(authorize(&a, &mk(Method::GET, "/", &[("host", "127.0.0.1:7421")])).is_ok());
        assert!(authorize(&a, &mk(Method::GET, "/?x=1", &[("host", "127.0.0.1:7421")])).is_err());
        assert!(authorize(&a, &mk(Method::GET, "/", &[("host", "other")])).is_err());
        // API: bearer or legacy token header, constant-time compared.
        assert!(authorize(&a, &mk(Method::GET, "/api/report", &[("host", "127.0.0.1:7421"), ("authorization", "Bearer session")])).is_ok());
        assert!(authorize(&a, &mk(Method::GET, "/api/report", &[("host", "127.0.0.1:7421"), ("x-atto-profiler-token", "session")])).is_ok());
        assert!(authorize(&a, &mk(Method::GET, "/api/report", &[("host", "127.0.0.1:7421"), ("authorization", "Bearer other")])).is_err());
        assert!(authorize(&a, &mk(Method::GET, "/api/report", &[("host", "127.0.0.1:7421")])).is_err());
        // Duplicate Authorization headers rejected.
        let r = axum::http::Request::builder()
            .uri("/api/report")
            .header("host", "127.0.0.1:7421")
            .header("authorization", "Bearer session")
            .header("authorization", "Bearer session")
            .body(Body::empty())
            .unwrap();
        assert_eq!(authorize(&a, &r), Err(StatusCode::UNAUTHORIZED));
    }

    #[test]
    fn ssr_page_escapes_report_and_renders_critical_path() {
        let markup = render_report(&test_app().report);
        let s: String = markup.into_string();
        assert!(s.contains("critical_path_work_ns"), "{s}");
        assert!(s.contains(">30<"), "{s}");
        assert!(s.contains("1"), "{s}");
        // Untrusted-looking content in the raw report must be escaped by maud.
        let evil = render_report(r#"{"complete":true,"dropped":0,"segment_count":1,"total_work_ns":1,"critical_path_work_ns":1,"critical_path":[1],"note":"<script>alert(1)</script>"}"#);
        let s: String = evil.into_string();
        assert!(!s.contains("<script>alert(1)</script>"), "{s}");
        assert!(s.contains("&lt;script&gt;"), "{s}");
    }

    #[test]
    fn url_decode_handles_form_encoding() {
        assert_eq!(url_decode("a%20b+c%7B"), "a b c{");
        assert_eq!(url_decode("100%"), "100%");
    }
}
