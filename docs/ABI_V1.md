# Fixed-record pilot (candidate, not adopted by compilers)

64 bytes, little endian: version u8, kind u8, reserved zero bytes 2..7; seven u64 fields at offsets 8,16,24,32,40,48,56: stream, sequence, monotonic timestamp, semantic site, allocation identity, generation, value. Kinds 1 allocation (bytes), 2 free (value zero), 3 CPU sample (positive collector period), 4 span duration (nanoseconds, not CPU time). Non-allocation identity/generation fields zero. Stream and site nonzero. Sequence starts at zero; no wrap. Session envelope must bind exact build, map, clock, stream, unit, initial inventory and terminal sequence/loss independently. No multi-stream ordering claim. The Rust codec and ledger are reference implementations, not an FFI or compiler ABI yet.

## Backend parity gates

Java: adapt existing CorePerf phase observations (see atto-source.java#1602); map wall-time spans, never reinterpret as CPU. LLVM, Rust, Forge, Cranelift: compiler-emitted post-lowering code ranges, runtime allocator callbacks, native sampler. Wasm, JS: explicit guest/host split and clock provenance; no unsupported syscall or PMU measurement. .NET: managed/native cost attribution and runtime hooks. HDL, realtime and Atto self-hosted: target-specific capability and explicit unsupported statuses. None of these producer integrations has been verified for this pilot.

Each producer must emit byte-identical golden records and independently derived semantic maps, execute allocation/free/generation and loss fixtures, test disabled/inactive instrumentation, and distinguish actual CPU periods from span durations. Preserve existing coverage/index contracts rather than treating either as profiling.

Generated Atto: compile-time metadata plus future typed hook calls; sealed AOT prohibits runtime source execution. Native allocator instrumentation needs non-reentrant bounded recording. Concurrent recorders require independently checked publication, loss accounting and quiescence; this ledger only accepts a single already ordered stream.
