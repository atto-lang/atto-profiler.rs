# Fixed-record pilot (candidate, not adopted by compilers)

64 bytes, little endian: version u8, kind u8, reserved zero bytes 2..7; seven u64 fields at offsets 8,16,24,32,40,48,56: stream, sequence, monotonic timestamp, semantic site, allocation identity, generation, value. Kinds 1 allocation (bytes), 2 free (value zero), 3 CPU sample (positive collector period), 4 span duration (nanoseconds, not CPU time). Non-allocation identity/generation fields zero. Stream and site nonzero. Sequence starts at zero; no wrap. Session envelope must bind exact build, map, clock, stream, unit, initial inventory and terminal sequence/loss independently. No multi-stream ordering claim. The Rust codec and ledger are reference implementations, not an FFI or compiler ABI yet.

## Backend parity gates

Java: adapt existing CorePerf phase observations (see atto-source.java#1602); map wall-time spans, never reinterpret as CPU. LLVM, Rust, Forge, Cranelift: compiler-emitted post-lowering code ranges, runtime allocator callbacks, native sampler. Wasm, JS: explicit guest/host split and clock provenance; no unsupported syscall or PMU measurement. .NET: managed/native cost attribution and runtime hooks. HDL, realtime and Atto self-hosted: target-specific capability and explicit unsupported statuses. None of these producer integrations has been verified for this pilot.

Each producer must emit byte-identical golden records and independently derived semantic maps, execute allocation/free/generation and loss fixtures, test disabled/inactive instrumentation, and distinguish actual CPU periods from span durations. Preserve existing coverage/index contracts rather than treating either as profiling.

Generated Atto: compile-time metadata plus future typed hook calls; sealed AOT prohibits runtime source execution. Native allocator instrumentation needs non-reentrant bounded recording. Concurrent recorders require independently checked publication, loss accounting and quiescence; this ledger only accepts a single already ordered stream.

## Concurrent recorder pilot

Append-only single-CAS reservation, fixed storage of atomic words, release publication, quiescent exclusive export. Requires targets with pointer, 8-bit and 64-bit atomics. Full, invalid or contended recording sets a sticky loss bit, not an exact count. No concurrent drain or reuse; snapshot refuses incomplete publication or insufficient output. Sequence ordinals order reservations, not event clocks or semantic happens-before. Do not feed multi-producer output to the ordered lifetime ledger without a separately verified ordering contract. This implementation uses no unsafe Rust; actual machine-level bounded latency and atomic support must be qualified by target. Thread stress tests are not a memory-model proof. A bounded two-producer interleaving model (capacities 0,1,2) is a separate abstract check, not a refinement proof.

Independent C golden-vector fixture checks little-endian encoding in GCC and Clang. It is a host reference test, not Atto compiler parity.

## Linux host observations

The Linux procfs pilot reads CPU counters and virtual/resident memory metadata for its own process. Values are raw clock ticks, bytes, and pages; no guessed conversion, stack sampling, actor attribution or exact heap measurement. Snapshot deltas reject process identity changes and counter regressions. Linux perf stack capture, relocation and executable map verification remain separate future work.

## Executed Wasm reference producer and generated Atto harness

The freestanding C reference fixture compiles to real Wasm and emits all four candidate record kinds into guest linear memory. The independent Node oracle checks all bytes (including high-bit u64 and reserved fields) and rejects three unknown kinds. Local Clang 17 / Node 22 executions at O0 and O2 passed. This is portable ABI evidence, not Atto compiler adoption.

Run the separate generated-source smoke test with an independently built trusted Rust/Wasm compiler: `ATTOC=/absolute/path/to/attoc node conformance/generated_atto.mjs`. Rust generates a complete metadata-only .atto program, the compiler produces actual Wasm, and the harness checks an import-free module, result 50, panic_code 0 and artifact hashes. It fails if the compiler is absent. This harness has not been executed on an actual Atto compiler here; it does not record runtime events or establish profiling parity.

## Actual cross-runtime byte transfer

Clang 17 compiles the existing freestanding C reference to Wasm (O0/O2); Node 22 copies actual guest bytes unchanged to a 256-byte fixture; an independent JVM reader validates fields, unsigned bit patterns and schema constraints. Executed locally in default JVM mode and interpreter mode: 4/4 executions, 16 record validations and 232 malformed-record rejections (58 per execution). Both optimization levels emitted identical bytes, SHA-256 7fed63f18adf52cddf6ce34fbc9acc20ce557476ccbfe4583d1793719740f485. This does not execute the Rust decoder or an Atto compiler/runtime. The Java reader is a fixture-only reference, not a production ingestion API. No native hook or guest profiling parity claim.

## Native sample relocation pilot

A normalized file-backed executable mapping carries run, process incarnation, mapping generation and image digest; its sequence lifetime and runtime address interval are half-open. The adapter derives a file offset, finds exactly one executable file-backed segment, then subtracts the declared link base. Padding is unknown; stale identity, ambiguous matches, overflow, out-of-lifetime observations and zero weight fail closed. The producer must independently validate ELF headers, image hashes, executable mapping events and sequence provenance. No raw perf/ELF parser, live stack capture, JIT symbolization or source-map authenticity claim. This is complementary to #2 session admission and #3 registry/probe census. Independent connector JavaScript interval model versus enumerated byte oracle: 46,080 cases, 3,504 mapped, 4,176 unknown, 38,400 invalid; all matched. Equivalent Rust regression authored, not executed.

Independent Linux C fixture: GCC and Clang, each PIE and non-PIE, O2 + UBSan, four executed successes. The fixture checks actual own-process executable mapping file offsets against the dynamic loader's independently obtained linked address. It reports no raw addresses. Exact tested fixture blob 7a2b7025664ee3aadd8cbc94c2ca9e7a801c3941. Not a Rust adapter execution or live perf sampling receipt.

## Rust consumer interoperability gate

The existing Wasm transfer fixture now also feeds the actual Rust codec and generation ledger in debug and release builds. The example checks four exact records, byte-identical re-encoding, 58 typed malformed-record rejections, live/peak totals and negative terminal count/loss cases. It reads at most 257 bytes and fails on a non-256-byte fixture. These are required CI commands, not an executed Rust result. Neither the producer nor this fixture establishes actual Atto compiler parity.

## Shared hook ABI (atto.tool-hooks.v1)

The compiler side of this tool now follows one cross-backend contract: [atto-common-source `docs/TOOL_HOOKS_V1.md`](https://github.com/atto-lang/atto-common-source/blob/main/docs/TOOL_HOOKS_V1.md), with its machine-readable form `contracts/v1/tool-hooks-v1.json` (merged in atto-common-source #319 and #323). The contract fixes:

- **Site identity:** the compiler-issued checked-body keys are canonical: function `<qname>/<arity>`, statement `<fn>/site/<n>`, guard `<fn>/g<n>`. Hooks with no static entity use the synthetic `<fn>/coverage/<n>`. The hashed `function_id` and `probe_id` are derived from these keys.
- **Hooks this tool requires:** see the catalogue's `required_for` column. A backend claims L2 for this tool only if every required hook is `supported` in its `attoc --instrument-capabilities` manifest.
- **Lowering modes:** `aot`, `aot_dormant` (runtime enable mask) and `jit`, with identical keys and semantics in every mode. Sealed AOT never needs a JIT.
- **Invariants I1–I8:** byte-identical erasure when off, no semantic change, a clock-free and allocation-free disabled path, bounded drop-and-count storage, no new identities at run time, and fail closed.

This repository's payload format, documented above, stays this tool's own. The contract decides only which hooks exist, how their sites are named, and how a compiler lowers them. `tools/atto-hooks-conform` in atto-common-source checks a backend's manifest and maps (L1/L2). L3 needs executed corpus receipts.

Backend status as of 2026-12-11: atto-source.rs declares this tool `L0` (unsupported). No backend has claimed it yet.
