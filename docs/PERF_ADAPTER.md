# Explicit legacy perf adapter

The seven fields of Java, LLVM and Rust's Atto perf Event source candidates use kind 1 span, 2 counter, 3 gauge, 4 instant. Profiler ABI v1 uses 1 allocation, 2 free, 3 CPU sample, 4 span duration. Numeric casting is incorrect. Common registry v1 currently contains seven spans (IDs 23..29). A future counter/gauge/instant requires explicit schema and semantics; never map it to allocation/free/CPU or elapsed.

The narrow adapter checks declared build/session, producer, registry, clock and timing-receipt binding; typed registry kind and site-map probe and sampling agreement; wall elapsed in normalized nanoseconds only; exact independently supplied timing interval; and positive trace/span IDs. Zero elapsed with ambiguous validity is rejected. A genuine zero with independent exact endpoints is accepted. HDL cycle counts cannot masquerade as nanoseconds. Active-phase elapsed is not interchangeable with wall elapsed or CPU time.

The v1 projection uses a build-local semantic site ordinal, normalized end timestamp, caller-supplied sequence, span duration, and reserved zero identity/generation fields. It retains the original signed fields (including outcome/value), trace/span/parent, interval and binding in a typed sidecar. Never export only the lossy binary record as a full causal span. The caller must independently validate registry and site-map provenance, runtime and interval provenance, trace identity, sequence and loss/completeness; this is not an authenticated parser or a compiler lowering. Current candidate buffers allocate when enabled. No enabled zero-allocation or native guest credit.

Rust #531 current head 241f6b983b2a42eb5776af507dc28114c33fccc5 includes a scalar counter-bank reference; its dedicated guest lane still queued at inspection. Java #1760 and LLVM #861 are merged source candidates. No producer changes here.

## Executed bounded independent model

2026-11-29: 21,504 combinations of raw kind (-1..5), declared kind (1..4), unit (ns/cycles/unknown), clock policy (wall/active), four endpoint pairs, raw elapsed (-1..2), identity match, interval evidence and site match. Independent connector JS branch model matched direct Boolean oracle for all cases: 3 accepted, 21,501 rejected. Five mutated rules were detected: ordinal casting/unsupported kind (12 disagreements), ignoring unit (6), ambiguous interval (3), site mismatch (3), active vs wall (3). Rust regression mirrors the same matrix; Rust execution is pending. No runtime/guest or provenance credit.

Registry refresh found unchanged numeric declarations at current Java main 679ca441d2b4f964d93cc0fd1a798a991fba6cd4, LLVM main 18b81eb491b50509aff28e29bc64e624d2c43ede, Rust candidate 241f6b983b2a42eb5776af507dc28114c33fccc5 and eight other default-branch blobs previously recorded in REGISTRY_PARITY.md. All 77 declarations matched; realtime remains explicit public. No new compiler producer implementation or runtime parity.
