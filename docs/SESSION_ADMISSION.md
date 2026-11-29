# Session admission reference model

The session module admits a single ordered CPU stream with a fixed full build/session/producer identity (reusing the foundation evidence BuildIdentity) and explicit homogeneous weight units. A scope receives each observed weight exactly once. Unknown cost remains visible. Declared sequence loss advances the expected sequence but never imputes unknown weights. Wrong identity/unit, duplicate/unannounced gap, zero weight or overflow invalidates the stream; accepted prefix totals remain observations. Gap-free prefix is not a completed capture: terminal receipts and digest verification are future integration work.

This is a bounded local Rust primitive, not an authenticated wire protocol, CPU sampler or proof of actual on-CPU duration. It is no_std-compatible and does not allocate. Integration with the foundation recorder and compiler maps needs a versioned import contract. Fuzz/race sessions should reuse identity checks but retain independent verdicts and checker metadata. Test instrumentation timing must not be used as a normal performance baseline.

Tests cover all exclusive scopes, mismatches in every identity field, mixed units, explicit loss, duplicate/gap rejection, arithmetic limits and zero weight. Further work: sequence epochs, terminal receipts, authenticated map import, bounded producer merge, real compiler fixtures and independently checked conservation models.

Validate the declared evidence session and producer identity before constructing a sample stream; the stream itself compares the supplied identity and does not authenticate it.
