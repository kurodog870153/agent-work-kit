---
name: "Backend outcomes"
description: "Use when server-side business behavior, persistence coordination, integration or backend operational outcomes are affected; not applicable to frontend-only work."
metadata:
  tags:
    - backend
    - server-side
---

# Backend outcomes

1. [Required] Preserve actual responsibility boundaries and business-operation semantics, including affected data lifecycle, consistency, idempotency, authorization and partial or uncertain outcomes. Confirm material changes to architecture or integration contracts; do not assume four layers.
2. [Required] Define affected success, input rejection, authorization, error and resource-boundary outcomes. Retain internal causes as needed without exposing stack traces, SQL, secrets or unnecessary internal identifiers. Derive binding and error-response behavior from actual handlers and tests.
3. [Required] Where external-state validation or data changes matter, identify target, actual side effects and acceptable recovery outcomes. Connected validation against databases, Redis, messaging or external APIs is a completion condition only when authorized; otherwise use available offline evidence and disclose unverified external outcomes. Record minimum necessary operational evidence and remaining external-environment risks; do not require a new service merely for observability.
