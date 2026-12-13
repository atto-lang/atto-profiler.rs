# AttoProfiler

Rust-first compiler-aware performance analysis for AttoLang: guest code, core, alloc, std, runtime and host. Companion to [AttoIndex](https://github.com/atto-lang/atto-index.rs), [AttoCoverage](https://github.com/atto-lang/atto-coverage.rs) and [AttoDebugger](https://github.com/atto-lang/atto-debugger.rs).

Follow the [organization AGENTS.md](https://github.com/atto-lang/.github/blob/main/AGENTS.md) and [AOT/zero-GC policy](https://github.com/atto-lang/.github/blob/main/docs/AOT_ZERO_GC_DYNAMISM_POLICY.md).

## Foundation
This branch provides a dependency-free Rust reference recorder, host allocation/sample accounting and initial test receipt vocabulary. The recorder is single-owner and no_std-capable, not a deployed guest ABI. No live sampling, compiler integration, wire parser, fuzz/race detector, CLI, telemetry integration or backend qualification yet.

    cargo test --locked
    cargo test --locked --release
    cargo check --locked --no-default-features

The proposed commands atto profile, atto test --fuzz and atto test --race belong to the CLI/test runner; profiler consumes the latter two modes' evidence without claiming their availability. See [contracts](docs/CONTRACTS.md) and [roadmap](docs/ROADMAP.md).

## Additional reference components

Candidate 64-byte ABI codec, single-stream allocation generation ledger, fixed-capacity multi-producer recording on supported atomic targets, normalized sample symbolization, deterministic build-time Atto metadata generation, and bounded race/outlier reference analysis. Linux self-procfs counters provide raw process CPU ticks and memory metadata; they are not a live perf stack collector. See [ABI design and parity gates](docs/ABI_V1.md). Rust tests and actual Atto compiler producers remain unqualified until executed.

## Project scope

CPU, memory and runtime profiling, including arenas, actor heaps, ownership transfers and fragmentation.

## First milestone

Attribute an allocation or long-lived arena to its actor and source span.

## Related proposals

This project covers the scope proposed under `atto-memory.rs`.

## CLI contract

Proposed public command: `atto profile`; the current foundation is a Rust library with no CLI. Fuzz/race belong to `atto test`; consuming their evidence does not implement those modes. No executable, CLI manifest, launcher registration or release is claimed.

### Specification and qualification

Follow candidate v1 [command inventory](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/commands-v1.md), [dispatch](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/dispatch-v1.md), [Rust layout](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/repository-layout-v1.md), [distribution](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/cli-manifest-v1.md) and [conformance](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/conformance-v1.md). The [recovered command reference PR](https://github.com/atto-lang/atto-cli-spec.md/pull/6) is a separate draft inventory. Source invocation above is README evidence, not a complete parser audit or executed qualification. Component-specific arguments belong to the Rust component; document all options, defaults, input/output and exit contracts before release. A descriptor or a help response alone is not managed release admission; direct and launcher-mediated real operations require executed positive and negative fixtures. Unsupported/not-executed are not passes.

## Runtime observability integration (candidate)

New no_std-compatible sample coverage arithmetic separates observed, attributed, unattributed and reported dropped counts; unmeasured loss remains unknown, zero denominator returns no ratio, and wide arithmetic avoids overflow. This is a reference projection, not live collection or proof of representativeness. Existing profiler ABI and recorder remain untouched.

Coordinate collection and the shared candidate event ABI with [atto-runtime-observability.rs](https://github.com/atto-lang/atto-runtime-observability.rs/pull/1). These independent host reference tests do not certify runtime capture, eBPF, compiled guest execution or backend parity. Use exact-head source-local CI; no private-source export.

Candidate recorder loss reports also preserve saturated lower bounds: the capture fraction is then an upper bound, never an exact ratio. This maps conceptually to runtime-observability PR #1 without changing the established profiler ABI. Two additional reference tests; execution pending.
