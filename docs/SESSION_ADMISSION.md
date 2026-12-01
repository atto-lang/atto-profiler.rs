# Session admission reference model

Single ordered CPU stream; full nonzero build/session/producer identity; homogeneous weight units. Scope totals partition observed cost. Declared gaps advance sequence without imputing weight. Wrong identity/unit, duplicate or unannounced gap, zero weight and overflow invalidate the stream. Accepted prefix totals remain observations.

A terminal receipt must match identity, unit, next sequence, lost observations and observed weight. Successful sealing prevents further mutation. Empty and lossy captures are distinct from CompleteDeclared; this label is internal consistency only, not trusted completion. The collector must authenticate terminal evidence, establish the beginning/end of the capture, and verify artifact/map digests independently.

No_std reference model, not a sampler, wire decoder, concurrent collector, authenticated attestation or proof of CPU duration. Fuzz/race evidence uses independent outcomes and checker metadata; do not mix their timings into ordinary performance baselines.

## Verification
The Rust integration test explores all 6^5 = 7,776 length-five traces of two sample classes, loss, sequence mismatch, zero weight and terminal seal against an independent sequence ledger. Invariants: exclusive cost conservation, exact loss, sticky invalidity, immutable terminal state and no promotion of empty/lossy captures. Boundary tests exercise u64 overflow, identity mismatches and zero identities. This is bounded model checking, not a proof for arbitrary executions or concurrent producers. Tests require real Rust execution; no pass asserted by source inspection.

Next: independent machine-level compiler maps, terminal provenance and multi-producer merging; real compiler fixtures and AOT equivalence.

The foundation ABI and allocation lifecycle ledger own fixed-width decoding and allocation identity/generation; this session model owns normalized exclusive CPU weight admission. A future authenticated adapter must bind the ABI stream ID to this producer identity, resolve semantic scope, verify the clock and unit, and normalize sequence/loss without falsely interpreting interleaved non-CPU records as missing CPU samples.
