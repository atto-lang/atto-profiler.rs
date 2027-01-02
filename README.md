# AttoProfiler

Rust-first compiler-aware performance analysis for AttoLang: guest code, core, alloc, std, runtime and host. Companion to [AttoIndex](https://github.com/atto-lang/atto-index.rs), [AttoCoverage](https://github.com/atto-lang/atto-coverage.rs) and [AttoDebugger](https://github.com/atto-lang/atto-debugger.rs).

Follow the [organization AGENTS.md](https://github.com/atto-lang/.github/blob/main/AGENTS.md) and [AOT/zero-GC policy](https://github.com/atto-lang/.github/blob/main/docs/AOT_ZERO_GC_DYNAMISM_POLICY.md).

## Foundation
This branch provides a dependency-free Rust reference recorder, host allocation/sample accounting and initial test receipt vocabulary. The recorder is single-owner and no_std-capable, not a deployed guest ABI. The only compiler integration is the call counts below. There is no live sampling, fuzz/race detector, telemetry integration or backend qualification yet.

    cargo test --locked
    cargo test --locked --release
    cargo check --locked --no-default-features

The proposed commands atto profile, atto test --fuzz and atto test --race belong to the CLI/test runner; profiler consumes the latter two modes' evidence without claiming their availability. See [contracts](docs/CONTRACTS.md) and [roadmap](docs/ROADMAP.md).

## Call counts of a native guest

`atto-profiler` reports how often each function of a program was called, and how many of those calls returned or failed. The counters are compiled in ahead of time. Nothing is timed or sampled. Two compilers produce such programs: atto-source.cranelift and atto-source.net.

### Cranelift

`run-native` runs the program and prints the report. The program must be one source file that Cranelift's nominal coverage accepts (no imports, no HTTP). It needs the native runtime of atto-source.llvm:

```sh
orescranelift emit-profile-nominal-object-v1 p.atto p.atto map.json > guest.o
SRC=atto-source.llvm/src/main/cpp
for f in NativeRecordRegion NativeIntArrayRegion NativeStringRegion; do cc -O2 -I "$SRC" -c "$SRC/oreslang/runtime/$f.c" -o "$f.o"; done
cargo run --manifest-path cli/Cargo.toml -- run-native map.json guest.o \
  --link NativeRecordRegion.o --link NativeIntArrayRegion.o --link NativeStringRegion.o
```

A program with actors, tasks or waiting functions needs the whole runtime. Name the script that builds it instead of the objects; what follows `--` goes to the runtime:

```sh
cargo run --manifest-path cli/Cargo.toml -- run-native map.json guest.o \
  --builder atto-source.llvm/scripts/build-native-source-cli.sh -- --carriers 2
```

Counting inside actors needs a Cranelift compiler with [call counts for actors](https://github.com/atto-lang/atto-source.cranelift/blob/main/docs/profile-object-v1.md).

### .NET

A .NET program writes its own counts when it exits ([how to build one](https://github.com/atto-lang/atto-source.net/blob/main/docs/call-counts-v1.md)). `report-calls` turns them into the same report:

```sh
cargo run --manifest-path cli/Cargo.toml -- report-calls map.json counts.bin
```

`--artifact FILE` also checks that the file is the one that the map describes.

### The report

The report is JSON (`atto-profiler.calls.v1`), most called function first. `precision` is `exact`, or `lower_bound` when a counter reached 4,294,967,295. The command checks the object against the map's digest and the counts against [CALL_COUNTS_V1](docs/CALL_COUNTS_V1.md). `unfinished` is the number of calls that neither returned nor failed: they were cancelled, or still ran when the program ended. It is null when a counter is full. `report-calls` does not know the exit status or the output, so those are null.

`run-native` reports nothing when a check fails, when the guest dies, or when it runs for more than 60 seconds or prints more than 1 MiB. Without `--builder` it also reports nothing when the guest calls `exit`. Guests are not sandboxed: run only trusted ones.

## Additional reference components

Candidate 64-byte ABI codec, single-stream allocation generation ledger, fixed-capacity multi-producer recording on supported atomic targets, normalized sample symbolization, deterministic build-time Atto metadata generation, and bounded race/outlier reference analysis. Linux self-procfs counters provide raw process CPU ticks and memory metadata; they are not a live perf stack collector. See [ABI design and parity gates](docs/ABI_V1.md). Rust tests and actual Atto compiler producers remain unqualified until executed.

## Project scope

CPU, memory and runtime profiling, including arenas, actor heaps, ownership transfers and fragmentation.

## First milestone

Attribute an allocation or long-lived arena to its actor and source span.

## Related proposals

This project covers the scope proposed under `atto-memory.rs`.

## CLI contract

Proposed public command: `atto profile`. Today the `cli/` crate builds `atto-profiler`, with `analyze`, `run-native`, `report-calls`, `serve`, `studio` and `mcp`. Fuzz/race belong to `atto test`; consuming their evidence does not implement those modes. No CLI manifest, launcher registration or release is claimed.

### Specification and qualification

Follow candidate v1 [command inventory](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/commands-v1.md), [dispatch](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/dispatch-v1.md), [Rust layout](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/repository-layout-v1.md), [distribution](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/cli-manifest-v1.md) and [conformance](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/conformance-v1.md). The [recovered command reference PR](https://github.com/atto-lang/atto-cli-spec.md/pull/6) is a separate draft inventory. Source invocation above is README evidence, not a complete parser audit or executed qualification. Component-specific arguments belong to the Rust component; document all options, defaults, input/output and exit contracts before release. A descriptor or a help response alone is not managed release admission; direct and launcher-mediated real operations require executed positive and negative fixtures. Unsupported/not-executed are not passes.

## Runtime observability integration (candidate)

New no_std-compatible sample coverage arithmetic separates observed, attributed, unattributed and reported dropped counts; unmeasured loss remains unknown, zero denominator returns no ratio, and wide arithmetic avoids overflow. This is a reference projection, not live collection or proof of representativeness. Existing profiler ABI and recorder remain untouched.

Coordinate collection and the shared candidate event ABI with [atto-runtime-observability.rs](https://github.com/atto-lang/atto-runtime-observability.rs/pull/1). These independent host reference tests do not certify runtime capture, eBPF, compiled guest execution or backend parity. Use exact-head source-local CI; no private-source export.

Candidate recorder loss reports also preserve saturated lower bounds: the capture fraction is then an upper bound, never an exact ratio. This maps conceptually to runtime-observability PR #1 without changing the established profiler ABI. Two additional reference tests; execution pending.

<!-- atto-cli-bootstrap:begin -->

## AttoLang CLI component

AttoLang execution and resource profiling CLI.

### Responsibilities

Measure CPU, memory, allocations, scheduling and actor performance.

### Command-line interface

Target launcher interface:

```bash
atto profile --help
```

Command availability depends on implementation,
launcher registration and release qualification.

### Architecture requirements

- All user-facing executables must be written in Rust.
- Use flags-2-env for command-line argument parsing.
- Maintain a versioned .cli-flags.toml.
- Use atto-cli-core.rs for shared CLI infrastructure.
- Support independent installation and versioning.
- Support delegation from the canonical atto launcher.
- Preserve argument ordering, boundaries and exit codes.
- Do not require Python for CLI execution.
- Preserve explicit error handling.
- Reject unsupported operations instead of silently succeeding.

### Installation and distribution

Qualified components should support:

- Atto managed component catalogs.
- Versioned HTTPS release archives.
- Homebrew, where an approved package exists.
- Local Rust source builds.

Installation instructions must distinguish available
release channels from planned distribution methods.

### Testing and conformance

Maintain appropriate:

- Rust unit tests.
- Integration tests.
- CLI argument parsing tests.
- Positive and negative acceptance tests.
- Property-based tests.
- Direct executable conformance tests.
- Launcher-mediated conformance tests.
- Cross-backend equivalence tests.
- Formal models and verification where applicable.

Tests must distinguish:

- PASSED
- FAILED
- UNSUPPORTED
- NOT_EXECUTED
- INCONCLUSIVE

A source-only check, skipped test or zero-step CI
workflow does not establish executable conformance.

### Repository metadata

| Property | Desired value |
| --- | --- |
| Repository | atto-lang/atto-profiler.rs |
| Language | Rust |
| Category | profiling |
| Homepage | https://atto-lang.github.io |
| Topics | atto-lang, rust, cli, developer-tools, profiling |

### Related repositories

- [AttoLang](https://github.com/atto-lang)
- [atto-cli](https://github.com/atto-lang/atto-cli)
- [atto-cli-core.rs](https://github.com/atto-lang/atto-cli-core.rs)
- [atto-spec](https://github.com/atto-lang/atto-spec)
- [atto-cli-spec.md](https://github.com/atto-lang/atto-cli-spec.md)
- [atto-cli-conformance](https://github.com/atto-lang/atto-cli-conformance)
- [atto-platform-conformance](https://github.com/atto-lang/atto-platform-conformance)
- [atto-tooling-conformance](https://github.com/atto-lang/atto-tooling-conformance)
- [atto-formal-verification](https://github.com/atto-lang/atto-formal-verification)
- [flags-2-env](https://github.com/flags-2-env/flags-2-env)

### Implementation status

Consult the repository implementation, exact-commit
test evidence and qualified release catalog.

This documentation does not independently establish
feature availability or backend parity.

<!-- atto-cli-bootstrap:end -->
