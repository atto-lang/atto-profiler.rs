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
