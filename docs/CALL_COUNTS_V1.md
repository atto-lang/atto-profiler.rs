# Scalar call-count admission v1

Typed Rust consumer for declared quiescent function counters, matching the experimental JS compiler PR atto-source.js#416. Accepts canonical contiguous artifact-local site ordinals and a caller-verified inventory size. Exact build, run and instance binding required. The caller must independently establish actual artifact/map identity, snapshot order, quiescence, completeness, no reset, and producer provenance. This API does not parse JSON or authenticate receipts.

A non-saturated site must conserve entries as normal plus exceptional exits, with wide sums. Saturated rows require maximum entered and a completed lower bound at least that maximum. Saturation is sticky in the producer, and no saturated snapshot yields exact deltas. Every site is checked for regression before returning any requested site delta. No aggregation across unrelated instances, wall times, semantic IDs, native AOT or full span-plan claim.

Tests authored; exact-head Rust execution required. Independent JS finite model used two sites, nesting depth up to three, cap three and all prefixes through eight operations (98,209 explored prefixes, 19,225 quiescent observations and 416 saturated site observations). Model checks against unbounded counters; not a Rust refinement proof or actual compiler execution.

## Monotone lower-bound progression

`progress` checks both declared snapshots, increasing snapshot ordinal, and nondecreasing entered/normal/exceptional counters for **all** sites. Sticky saturation cannot clear. It returns Exact only when every row is unsaturated, and LowerBound otherwise. `exact_delta` uses this gate and never returns an exact result when any site saturates. Neither monotonicity nor the caller's binding authenticates a producer, detects every reset, or proves that no unobserved work occurred.

Independent bounded JavaScript oracle: cap 3, actual normal/exceptional total at most 8, 18 distinct clamped observations, all 324 ordered pairs checked against existence of monotone true-count witnesses. 116 accepted (35 exact, 81 lower-bound), 208 rejected; no disagreements in this domain. Removing sticky saturation rejects fewer pairs (2 false admissions); removing monotonicity yields 128 false admissions. Rust regression exercises the real u32 saturation boundary. No arbitrary-history proof or compiled JS producer credit.

Related qualification: JS #416 head dfb6d98d67e8f8fa76c291f968b68c3fe8a686ce has separate entry-only and call-count exports and actual emitted-ESM tests (workflow 46554744395 pending at audit). Rust #531 head a260dee3a8d2afabd0cda5796fdbe9ed56c46bad passed dedicated compiled Wasm scalar policy and registry tests (46537790220), not automatic function-call counters. Keep these evidence categories separate. No new backend producer in this consumer PR.

## Saturation feasibility refinement

For a completed, quiescent observation with sticky saturation, the underlying entry count exceeded the counter cap. If both observed exit counts are below the cap, both are exact, so their sum must strictly exceed the cap. A sum equal to the cap with neither exit counter clipped contradicts the saturation flag. When at least one exit counter equals the cap, a greater underlying count remains possible. The previous rule incorrectly accepted split sums equal to the cap. Independent finite oracle at cap 3 enumerated all 128 tuples (18 realizable), found two false admissions in the original rule, and zero disagreements after refinement. This is a bounded arithmetic model, not execution of the Rust tests. Six Rust regressions are now authored.

## Call-count frame pilot (paired with JS #416)

This is a distinct bounded snapshot interchange, not an extension of ABI v1 span/allocation event ordinals. Header 24 bytes: ASCII ATTOCC01, row count u32 little endian, reserved u32 zero, snapshot ordinal u64 little endian. Each row 20 bytes: site, entered, normal, exceptional (four u32 LE), saturation byte 0/1 and three reserved zero bytes. Exact length, 1..512 rows, canonical contiguous sites, and row conservation/saturation validated before any output writes. Decode uses caller storage, no allocation; unused output is not exposed. External expected build/run/instance and inventory are mandatory. No authenticating frame checksum, transport or snapshot lineage claim; caller must verify bytes and producer separately. Golden fixture matches the six-call JS scalar example (divide 6/4/2, outer 6/3/3) at ordinal 1. A matching independently constructed golden is not evidence that a real guest artifact was transferred. Paired compiler guest test and Rust regression execution required.

## Open snapshots

A program with actors, tasks or waiting functions can end while calls are still open, and a cancelled call neither returns nor fails. `decode_open_frame` reads the same bytes for such a program. Every check stays except one: a row that is not saturated needs `normal + exceptional <= entered` instead of equality. `Row::unfinished` is the difference, and is `None` for a saturated row. An open snapshot can't show why a call did not end.

The producer must read the two ends of a row before `entered`. Otherwise a call that starts and ends in between makes a correct program look inconsistent.
