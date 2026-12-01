# Scalar call-count admission v1

Typed Rust consumer for declared quiescent function counters, matching the experimental JS compiler PR atto-source.js#416. Accepts canonical contiguous artifact-local site ordinals and a caller-verified inventory size. Exact build, run and instance binding required. The caller must independently establish actual artifact/map identity, snapshot order, quiescence, completeness, no reset, and producer provenance. This API does not parse JSON or authenticate receipts.

A non-saturated site must conserve entries as normal plus exceptional exits, with wide sums. Saturated rows require maximum entered and a completed lower bound at least that maximum. Saturation is sticky in the producer, and no saturated snapshot yields exact deltas. Every site is checked for regression before returning any requested site delta. No aggregation across unrelated instances, wall times, semantic IDs, native AOT or full span-plan claim.

Tests authored; exact-head Rust execution required. Independent JS finite model used two sites, nesting depth up to three, cap three and all prefixes through eight operations (98,209 explored prefixes, 19,225 quiescent observations and 416 saturated site observations). Model checks against unbounded counters; not a Rust refinement proof or actual compiler execution.
