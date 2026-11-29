# AttoProfiler

Rust-first compiler-aware performance analysis for AttoLang: guest code, core, alloc, std, runtime and host. Companion to [AttoIndex](https://github.com/atto-lang/atto-index.rs), [AttoCoverage](https://github.com/atto-lang/atto-coverage.rs) and [AttoDebugger](https://github.com/atto-lang/atto-debugger.rs).

Follow the [organization AGENTS.md](https://github.com/atto-lang/.github/blob/main/AGENTS.md) and [AOT/zero-GC policy](https://github.com/atto-lang/.github/blob/main/docs/AOT_ZERO_GC_DYNAMISM_POLICY.md).

## Foundation
This branch provides a dependency-free Rust reference recorder, host allocation/sample accounting and initial test receipt vocabulary. The recorder is single-owner and no_std-capable, not a deployed guest ABI. No live sampling, compiler integration, wire parser, fuzz/race detector, CLI, telemetry integration or backend qualification yet.

    cargo test --locked
    cargo test --locked --release
    cargo check --locked --no-default-features

The proposed commands atto profile, atto test --fuzz and atto test --race belong to the CLI/test runner; profiler consumes the latter two modes' evidence without claiming their availability. See [contracts](docs/CONTRACTS.md) and [roadmap](docs/ROADMAP.md).
