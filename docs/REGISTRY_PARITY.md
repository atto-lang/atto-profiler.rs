# Shared registry and generated Atto source

Use the existing atto-common-source `atto.perf-probes.v1` registry, not a new profiler-owned numeric namespace. Build-local semantic site ordinals remain distinct from stable registry IDs. The Rust generator accepts typed rows, mirrors the common generator's bounds (4096 probes, positive int32 ID, ASCII name <=120, divisor 1..65536), rejects normalized collisions, and emits a deterministic PerfIds module. The compiler must still verify generated source, reserved identifiers and import conflicts. Source comparison is deliberately restricted to the canonical generated syntax; it is not a general Atto parser.

2026-11-29 static cross-repo comparison (executed using the connector JS evaluator, not compiler runs):
- common registry: atto-common-source#136 head d68334680644c3df9143dbcae3e0127b4bbadec3 blob 0f6c3c734d310f27957a8d1b36324082dc160526.
- Rust #531 head 543c7c4efb66adc70cc528ddd6c70be9ddf520da blob b38392fce985d22741725c09c9404a7af266969b: 7/7.
- Java #1760 head 26108bedebce671d68ca12b2788fca62bfce8e0f blob 5342d6d96300de5402d0df2ac66908762b69be29: 7/7.
- LLVM #861 head 412707f673996962d7ecd365c2d37ec41c823127 blob dde1e55b55ee0bbb9290ae324f0f1910983b435a: 7/7.
21 declarations matched. Other backends and actual guest execution remain unverified. The golden numeric fixture is not a substitute for import/link tests.

Next: make compiler-owned typed instrumentation plans and independent retained-site maps reference the registry digest; compile generated modules on each target; prove disabled probes erased, run normal/error/cancellation paths and bounded buffers. Existing CorePerf spans remain wall-time observations, never CPU sample weights. No runtime source generation for sealed AOT. Fuzz and race producers remain separate test modes, with exact evidence identities.

## Extended exact-revision source audit
All seven numeric declarations matched on each of eleven compiler candidates/main revisions (77/77). The following additional default-branch commits were independently read; the first seven use blob b38392fce985d22741725c09c9404a7af266969b:
- net: 9a4781b6671971a01c2d520bdfaca7651e239374
- wasm: c830669b0554ff3642633f2520298fe7a527f483
- js: 60c94d08e3ba7202bd1ba28dadd397fec257d673
- forge: 124e303eda87b80a972af822760af7ed17c78060
- cranelift: 0f454568d3ab1a509b9635f0551bd314b72cb445
- atto: 983805b117fd51b110abddc29adf0174173537df
- hdl: 2b4323ec2b0e4f3f4bdb200905a6bedd2bd1bf7a
- realtime: 633f2e9a2fb34492aae9dc4d0cfa7590b89cf0de, blob 8ede2003a02567e620e15656fd3dbbb07a2c1ec2, explicit public module.

Compared complete normalized declaration modules in connector JS, not just a substring search. The new visibility parameter handles realtime's explicit public module without loosening default verification. All compiler execution cells remain NOT_VERIFIED; HDL cycles are not nanoseconds, and realtime requires its own preallocation/timing proof.

## Shared behavioral sampling corpus

The 53-row fixed scalar-policy corpus `conformance/perf_policy_vectors.tsv` separates expected behavior from backend-specific implementation. It checks signed i64 limits, invalid divisors, buffer bounds, clock regression and drop saturation. Use `node conformance/perf_policy_vectors.mjs` for the independent BigInt oracle and `node conformance/perf_policy_vectors.mjs --emit-atto` for a standalone test driver body (requires original backend policy functions to be compiled alongside it). Exit zero means all cases matched; positive exit identifies the first row. Adapt syntax only, not expected values. The driver is not an import/link test or a guest execution receipt. Rust #531 portable binary-reduction candidate differs from quotient-based LLVM/net/wasm/forge/cranelift/js/hdl/realtime sources; self-hosted Atto uses Integer.rem. Java main f1698af42b908058d1ae09957e2c4bf3fe370f8d has no core/perf_policy.atto at that path, so do not label it missing all profiling features. Distinct implementations are permitted; only actual backend execution against the shared values can qualify parity. CI adds the oracle, not a substitute for compiler qualification.

The extension preserves the original 41 row numbers and appends 12 boundary cases: maximum sampling divisor neighbors, extreme probe IDs, near-maximum clock values, extreme buffer occupancy/capacity, and drop saturation. Host oracle evidence is not compiled Atto guest evidence.
