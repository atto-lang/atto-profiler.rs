# Atto Studio integration

The profiler is a native tool, not a Wasm extension, so it integrates with
[Atto Studio](https://github.com/atto-studio) through the versioned
protocol (`atto-studio-protocol`, v1.0) and MCP-style command descriptors —
not through `atto-studio-extensions` manifests, which require a Wasm entry.

## Descriptor

`atto-profiler studio` prints a bounded JSON descriptor:

```json
{"id":"atto.profiler","version":"0.1.0","protocol_version":"1.0","kind":"native_tool",
 "capabilities":["critical_path","trace_analysis"],
 "commands":[{"id":"profiler.analyze","title":"Analyze profiler trace"},
             {"id":"profiler.serve","title":"Serve profiler web UI"}],
 "permissions":[{"kind":"fs_read","path_glob":"**/*.json"},{"kind":"ui_notify"}],
 "limits":{"max_trace_bytes":1048576,"max_segments":100000}}
```

Ids are lowercase dot-separated and bounded; permissions are requests, never
grants — the host still applies its own policy. The descriptor is validated
by unit test (`studio_descriptor_is_bounded_json`).

## Surfaces

- `atto-profiler analyze TRACE.json` — offline critical-path report (JSON).
- `atto-profiler serve [--port PORT] [--trace TRACE.json]` — loopback-only
  web UI; `/api/report` requires the per-launch token from the URL fragment.
- `atto-profiler mcp` — stdio JSON-RPC MCP server for Atto Studio hosts
  (via `atto-studio-mcp`): `analyze_trace` and `studio_descriptor` tools,
  1 MiB line bound, initialize → `notifications/initialized` state machine,
  protocol versions `2025-06-18` / `2024-11-05` negotiated.
- The library remains the analysis authority; the UI only renders its report.

## Hardening notes

- Trace input is capped at 1 MiB before parsing; JSON nesting/value budgets
  fail closed; incomplete or dropped traces are rejected, never zero-filled.
- `serve` binds `127.0.0.1` only, checks the `Host` header, caps headers and
  read time, and serves no state beyond the one report.
- No live sampling, no network egress, no new dependencies (std-only CLI).
