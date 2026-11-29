# Proposed profiler contracts (v1 design, not yet wire implementations)

## Identity and evidence
- profile-map: exact source tree, compiler SHA, flags, target, executable hash, static manifest, semantic site, physical code range, inline stack and origin scope (guest/core/alloc/std/runtime/host/kernel/unknown). JIT maps carry generation and lifetime. No line-only joins.
- profile-session: instance, boot, run, workload, collector, clock domain, capability and instrumentation mode; bind to exact map and artifact. Preserve loss, gaps, saturation, partial observations and sampling policy.
- profile-event: versioned bounded records, sequence and monotonic timestamp, actor incarnation, thread/task, optional trace/span and semantic IDs. Separate physical cost from causal owner.
- profile-capabilities: unsupported, unmeasured, sampled, instrumented; capability does not certify measurement quality.
- profile-report: distinguish sampled estimates, exact eligible counts, unknown/unattributed and incomplete evidence. Never infer CPU time from wall duration; never infer RSS from live allocations.

The current Rust types are a local reference model, not these wire schemas. Single-owner recorder has fixed capacity; no concurrent producer or drain semantics. Host accounting assumes a complete ordered stream with an empty initial inventory; record loss or inconsistent events invalidates exact totals. IDs in the pilot are run-local; production allocation identities need allocator/instance/generation fencing and reuse rules.

## Test integration: atto test --fuzz and --race

The test runner owns execution, input/schedule exploration, findings and verdicts. AttoProfiler consumes typed, exact-build evidence; AttoCoverage owns test coverage, AttoIndex static facts, AttoDebugger causal traces. No duplicate fuzz engine or race detector in the profiler. No CLI availability assumed.

- Fuzz: retain campaign/test/run identity, generator version, seed, corpus digest, input digest, execution budget, outcome, minimized replay artifact reference and coverage map. Track per-input time/allocations, resource growth, timeouts and coverage-guided performance outliers. Raw input is opt-in and stays in the test artifact store.
- Race: retain detector/backend/version, happens-before model, access site and allocation generation, actor/task/thread identities, synchronization edges, schedule digest, observation gaps, finding kind and replay reference. Distinguish conflicting accesses, logical actor ordering failures, deadlock and contention. Contention alone is not a data race. Timestamp ordering alone is not happens-before.
- A finding may be observed even with partial evidence; no finding observed is not proof of race freedom or fuzz completeness. Unsupported, not executed and inconclusive are distinct. Sampled CPU stacks are not race-detector evidence.
- Compare performance only among equivalent instrumentation modes; race detectors and fuzz scheduling can substantially perturb behavior. Re-run representative workload without correctness probes for performance baselines.
- Production profiler exposes read-only evidence queries; replay or test execution requires explicit runner invocation. No raw addresses/payloads or arbitrary guest evaluation by default.
- Acceptance: real compiler-run fixtures for race/no-race, controlled interleavings, reproducible fuzz seeds and shrinking, known resource-growth fixtures, exact-build mismatch rejection, dropped-event handling, and cross-backend capability gaps. These are planned, not implemented.

## AOT and collection boundaries
Strict sealed guest AOT: precompiled probes only; no executable patching or JIT fallback. Guest profiling disabled means no linked probe runtime. Enabled recording is bounded and must not allocate, block, suspend or throw; measure inactive/active overhead. Host sampling and symbolization are independent adapters. Managed host GC is not guest GC. Syscall and hardware metrics need platform permission and explicit target capability.

## In-memory evidence pilot

The evidence module validates declared nonzero build/session identities and test receipt consistency. Fuzz and race observations cannot substitute for one another. A clean observation requires a complete, loss-free, nonempty observation; a finding can survive partial collection. No result certifies a race-free program. Comparison eligibility requires independent run IDs, matching compiler/configuration/target, workload, environment, collector and measurement policy, and matching ordinary profiling instrumentation. Correctness-instrumented fuzz/race runs are excluded from ordinary performance comparisons. The validator does not hash inputs, authenticate producers, establish actual environment equality or compute statistical significance. Wire encoding, producer validation and storage remain pending.

## In-process Atto and native hooks

Rust host tooling generates deterministic .atto source at build time; the pilot emits only ABI version and numeric site metadata functions using the function syntax of AttoIndex's pay.atto fixture. It does not emit invented telemetry calls or claim successful compilation. Production compiler lowering should insert typed calls to an independently reviewed precompiled runtime ABI, with fixed buffers, disabled probes erased, and no guest allocation/blocking/reentry. Generated guest helpers should be compiled by each supported compiler, with reserved names and isolated generated modules, excluded from ordinary guest cost or classified as instrumentation. No dynamic source execution in sealed AOT. JIT targets may lower the same typed probes only within permitted profiles. Core/alloc/std hooks must avoid recursion and track physical allocator activity separately from semantic ownership operations.

## Sampling and diagnostics pilots

The symbolizer accepts normalized image digest/relative offset/period rows and disjoint half-open physical ranges. It does not parse raw perf output, relocate ASLR addresses, resolve DWARF, or verify image digests. A future Linux collector must capture real samples, mapping generations, image/build identities and event units with loss; never join runtime virtual addresses directly to relative ranges. Unknown stays unknown.

The bounded happens-before reference accepts externally established edges, rejects cycles, and flags unordered overlapping accesses from distinct declared actor contexts under complete input assumptions. It is not a race detector; actor IDs do not establish independent execution contexts in the general case. Access identities include allocation generations. Atomic semantics, memory model, lock/channel transitions, thread/task context and evidence validation remain necessary. Fuzz ratio helper flags observed resource outliers using integer arithmetic; it requires separately comparable observations and is not a statistical test.

See [candidate fixed-record ABI](ABI_V1.md) for the initial endian-defined codec, generation ledger and backend integration gates. No producer has adopted it yet.
