# Metric dimensions: the full measurement surface (draft proposal)

Status: **design note.** The roadmap (`docs/ROADMAP.md`) already sequences CPU
sampling, allocation hooks and actor scheduling work. This note maps the six
roadmap metric dimensions — CPU, actor scheduling, heap growth, allocation
rates, mailbox pressure, cache locality — onto what the contracts support
today, so each dimension has a named home before its implementation PR.

## Dimension map

| Dimension | Today | Evidence / gap |
| --- | --- | --- |
| CPU | Partial | Real CPU sampling is P0 in the roadmap; `CONTRACTS.md` fixes bounded single-owner recording |
| Actor scheduling | Partial | P1 "actor scheduling and causal attribution"; `ACTOR_LATENCY.md` covers latency accounting |
| Heap growth | Gap | No growth-over-time dimension; allocation hooks exist, retention is not separated from churn |
| Allocation rates | Partial | Allocation hooks are P0; rate attribution to semantic locations is implied but not dimensioned |
| Mailbox pressure | Gap | No mailbox-depth or queueing-latency metric in docs or contracts |
| Cache locality | Gap | No hardware-counter adapter yet (off-CPU/IO/hardware adapters are P1) |

## Proposed contract shape

One dimension = one metric family with a declared producer, unit, aggregation
window and loss accounting, following the existing conventions:

1. **Heap growth.** Retained-heap high-water mark per allocation lifetime class
   (short-lived vs long-lived, once ownership classes are modeled — the P1
   "allocation lifetime and ownership costs" item). Growth over time must be
   distinguishable from fragmentation: report both only when two producers back
   them; never infer one from the other.
2. **Mailbox pressure.** Per-actor sampled mailbox depth and per-message
   admission-to-receive delay, emitted by the same bounded recorder. Depth is a
   sample, not a maximum: report the sampling basis with every value, the same
   discipline as CPU sampling.
3. **Cache locality.** Hardware counters via the P1 adapter work, labeled by
   counter availability per backend. A backend without the counter reports
   absence, never a default.

## Rules carried from existing docs

- Every dimension names its exact build/map identity (the join discipline in
  `CONTRACTS.md`); measurements never attach to source locations by file/line
  alone.
- Loss and attribution coverage accounting (open PR #31) applies per dimension:
  a dropped sample is recorded, not silently excluded from the denominator.
- Enabled/disabled semantic equivalence (roadmap verification) is per
  dimension, not per binary — enabling mailbox pressure must not perturb CPU
  sampling beyond the declared observer overhead budget.

## Evidence and next steps

No new measurement is claimed here. First implementation step: heap growth as a
derived view over the existing allocation hooks in one fixture, with the
retained-vs-churn split explicitly marked unsupported until a lifetime class
exists. Mailbox pressure follows once one backend emits depth samples; cache
locality waits for the hardware adapter.