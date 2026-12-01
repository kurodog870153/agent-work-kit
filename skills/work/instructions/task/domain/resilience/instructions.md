---
name: "Resilience and resource boundaries"
description: "Use when the delivered system has remote calls, queues, scheduled work, batches, concurrency, pools, health or degradation concerns."
metadata:
  tags:
    - resilience
    - resource-limits
---

# Resilience and resource boundaries

1. [Required] Define the delivered system's material failure, end-to-end time budget, cancellation, capacity and partial-success boundaries. Avoid unbounded waits, queues, threads or resource growth; choose limits from actual workload and requirements.
2. [Required] For application retry behavior, allow only transient failures with idempotency, a key or safe deduplication; define necessary attempts, backoff/jitter, total budget and stop outcomes. Do not retry permission, validation or deterministic business failures, or uncertain non-idempotent operations. Compensation needs applicable authorization. These are product behavior constraints, not a fixed Host retry process.
3. [Required] Preserve resource limits, backpressure/rejection/degradation and recovery semantics; distinguish liveness, readiness and degraded capability when health contracts apply. Keep operational signals useful and free of secrets. New resilience components require actual need and confirmation of material dependency or runtime changes; evidence must distinguish triggering, limits, nonretryable outcomes, exhaustion and recovery.
