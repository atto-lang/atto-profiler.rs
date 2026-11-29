# Recorder concurrency abstraction

The three-producer finite model assumes sequentially consistent interleaving, a single valid input and reservation attempt per producer, atomic abstract payload write and publication, no slot reuse, and export only after quiescence. It models stale reservation rejection, capacity, data ownership, and sticky loss. It does not prove multiword atomic memory publication, Rust weak-memory refinement, hardware lock freedom, or runtime integration.

Independent JavaScript evaluator execution (2026-11-29): capacities 0,1,2,3 respectively explored 27/233/530/638 reachable states and 54/444/1056/1308 transitions; terminal states 1/12/21/21. Total 1428 states, 2862 transitions. No invariant violations in the reference abstraction. Removing CAS validation, loss marking, or writing data before publication each produced a counterexample. The Rust regression reproduces the abstraction and expected counts; Rust execution pending CI.

Next: verify actual acquire/release publication and reservation semantics with a memory-model checker (Loom or equivalent), test individual data-word writes, producer cancellation/panic, actor generations, loss receipts, and disabled/inactive guest overhead. Do not claim production race freedom from this bounded abstraction.
