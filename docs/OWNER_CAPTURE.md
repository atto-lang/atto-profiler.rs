# Caller-owned preallocated capture reference

This is distinct from Recorder<N> (typed sample prefix) and ConcurrentRecorder<N> (reservation order with atomics). The ABI writer borrows initialized caller-owned storage of at most 65536 records (4 MiB of payload at maximum). No heap, clock, atomic, blocking or I/O is introduced by this writer. A disabled or full writer never calls the factory. Caller-side closure construction/destruction or factory body may still allocate or have effects; compiler must prove those effects absent on the production guest path. Full/invalid writes preserve existing bytes and count loss; only initialized prefix is exported; consumption seals the writer. Sequence is assigned to accepted records, not a claim of complete original observations. No run completeness or authentication from a declared receipt.

Independent C host reference executed locally (exact blob 1864db6cb59aa3a86c242a886e03702bf93bcfe7): GCC and Clang at -O0 and -O2, all with -Wall -Wextra -Werror -fsanitize=undefined. Each passed 7290 finite histories and 43740 transitions (enabled/disabled, capacity 0..4, six actions from valid0/valid1/invalid), untouched canaries, loss count, factory-call count and saturated loss boundary. This is a native host reference, not Rust implementation execution or compiler-generated guest proof. Rust integration tests mirror the finite corpus, pending CI.

Actual compiler/runtime integration still needs a preallocated per-owner region, validated probe metadata, no allocations in lowering/constructors and drop, physical retirement before release, bounds and resource budgeting, independent no-allocation instrumentation, and exact compiled-guest receipts. No new event vocabulary, no source injection, no runtime JIT.

## Eleven-backend buffer source audit

Inspected source files at current default branch blobs (Rust candidate and Java/LLVM revisions noted below). Allocation-capable event storage remains in 9/11:
- Rust #531 candidate 241f6b983b2a42eb5776af507dc28114c33fccc5, alloc buffer blob 3f2511e4764a0845c90886e1d964cc05d0ba1e1b.
- Java main 679ca441d2b4f964d93cc0fd1a798a991fba6cd4, stdlib/perf.atto blob 78128c13a6800189dddf6e01f30feccd4948d6dd.
- LLVM 275fd9922e2c5dd4d14e1f3502faaa1b4344a783.
- Forge da70ac5355b4ed119d9d18def9ad884b7eb96be4.
- Cranelift 72246d4c465d117ebddc9ef7821372209f2965e4.
- .NET 0f099f61384fb8c72a5c13c420da33208e9066ad.
- Wasm 237647b1639bd8813c56d315f3ad44b0b510128e.
- JavaScript 99377e9567a3a216fe60f2696e0dff89f23e3709.
- Atto c515c02561d502ac145921e2cdfaa48fa20afe71.

HDL stdlib/perf_counter_slots.atto d3c86873706828fa0bf634e1b455fb80e24f145d and realtime stdlib/alloc/perf_trace_slots.atto 7a85a797faba4b1eccc94871a6a2d382f1eac3fc expose only scalar admission policy, not actual storage. Both guard capacities 1..65536 and saturate reachable nonnegative drop counts at signed int32 maximum; for malformed negative or above-max input, HDL returns the original value whereas realtime clamps. Their core perf_next_dropped helpers both clamp. Resolve the malformed-state policy explicitly before claiming parity; do not confuse source policy with physical storage or compiled behavior. Profiler capture uses u64 saturation, not a conversion of backend signed counters. Any saturated upstream drop indicator must retain incomplete/lossy evidence rather than claim an exact lost count.

Rust #531 dedicated static and real Wasm policy jobs are still queued at inspection; no executable storage evidence. Compiler changes not made in this wave. The proposed common shape is caller-owned bounded capacity, no enabled-path allocation, reject before clock/event construction, no overwrite, explicit loss, and export only after ownership/quiescence. Keep hardware cycles distinct from nanoseconds.
