# Bounded weak-memory recorder verification

The isolated Loom crate uses path modules to compile the actual production recorder and wire codec, with an alternate atomic import module. Production uses core atomics and retains no external dependencies, including no_std builds. The two exclusive-borrow snapshot reads change from get_mut to Relaxed loads so the same source works under Loom; writers are already quiescent and their thread joins establish happens-before. No concurrent reader, slot recycling, or new public API.

Five cases cover zero/one/two slots, two valid attempts, valid/invalid, both invalid; two spawned writers, one attempt each, preemption bound 2, branch limit 1000. Check unique contiguous successful reservations, explicit loss, exact decoded records including assigned sequence, output capacity rejection, untouched suffix and repeat export. No permutation/time cutoff configured; a CI timeout is failure, not proof. This is bounded schedule exploration, not all thread counts or all weak-memory behaviors. No production performance claim. Loom 0.7.2 pinned in isolated manifest; transitive lock is generated and hashed in CI, not yet committed, so not a fully reproducible dependency closure.

Independent local sequential-consistency abstract model with eight separate word writes and publication, two writers, capacities 0–2, three validity configurations: 545 states, 908 transitions, 15 terminal states, zero violations of bounds, unique prefix, complete words/publication and explicit loss. This is not Loom execution or Rust refinement. Local Rust unavailable; actual Loom and normal Rust CI pending.

Complementary to #5 single-owner capture, #9 transport, #12 arithmetic and #14 decoder proof. No private source transfer.
