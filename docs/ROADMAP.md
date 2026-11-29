# Roadmap

P0: exact-build schema and validators, bounded single-owner recording, host accounting, real CPU sampling and allocation hooks, compiler-native semantic/physical maps, independent lowering inspection, test evidence integration. Start with Rust/LLVM or a supported Wasm fixture; compare real executions rather than copying maps.

P1: actor scheduling and causal attribution, clock uncertainty, allocation lifetime and ownership costs, off-CPU, I/O/syscall and hardware adapters, core/alloc/std benchmark corpus, reproducible regression comparisons.

P2: SQLite performance store with versioned views, read-only MCP/AQL, pprof/Speedscope/Perfetto export, cross-backend capability matrix, managed telemetry integration.

Verification: bounded reference accounting, independent state-machine model, concurrency model for any future multi-producer buffer, overflow/loss tests, negative schema tests, enabled/disabled artifact and semantic equivalence, exact-head real guest tests, calibration and observer overhead. No zero-step CI pass or unsupported target parity claim.
