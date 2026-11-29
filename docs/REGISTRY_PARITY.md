# Shared registry and generated Atto source

Use the existing atto-common-source `atto.perf-probes.v1` registry, not a new profiler-owned numeric namespace. Build-local semantic site ordinals remain distinct from stable registry IDs. The Rust generator accepts typed rows, mirrors the common generator's bounds (4096 probes, positive int32 ID, ASCII name <=120, divisor 1..65536), rejects normalized collisions, and emits a deterministic PerfIds module. The compiler must still verify generated source, reserved identifiers and import conflicts. Source comparison is deliberately restricted to the canonical generated syntax; it is not a general Atto parser.

2026-11-29 static cross-repo comparison (executed using the connector JS evaluator, not compiler runs):
- common registry: atto-common-source#136 head d68334680644c3df9143dbcae3e0127b4bbadec3 blob 0f6c3c734d310f27957a8d1b36324082dc160526.
- Rust #531 head 543c7c4efb66adc70cc528ddd6c70be9ddf520da blob b38392fce985d22741725c09c9404a7af266969b: 7/7.
- Java #1760 head 26108bedebce671d68ca12b2788fca62bfce8e0f blob 5342d6d96300de5402d0df2ac66908762b69be29: 7/7.
- LLVM #861 head 412707f673996962d7ecd365c2d37ec41c823127 blob dde1e55b55ee0bbb9290ae324f0f1910983b435a: 7/7.
21 declarations matched. Other backends and actual guest execution remain unverified. The golden numeric fixture is not a substitute for import/link tests.

Next: make compiler-owned typed instrumentation plans and independent retained-site maps reference the registry digest; compile generated modules on each target; prove disabled probes erased, run normal/error/cancellation paths and bounded buffers. Existing CorePerf spans remain wall-time observations, never CPU sample weights. No runtime source generation for sealed AOT. Fuzz and race producers remain separate test modes, with exact evidence identities.
