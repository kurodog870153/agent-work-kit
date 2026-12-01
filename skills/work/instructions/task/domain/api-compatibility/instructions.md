---
name: "Public contract compatibility"
description: "Use for affected public or consumer-visible APIs, events, data, errors, libraries or CLI contracts regardless of technology."
metadata:
  tags:
    - api-compatibility
    - consumer-contract
---

# Public contract compatibility

1. [Required] Assess identifiable direct and indirect consumers, contract sources and deployment/version relationships; judge compatibility by preserved promised behavior, not compilation or one successful call. Favor compatibility when external consumers are unknown and report remaining risks.
2. [Required] Define affected structural and behavioral outcomes: names, types, schema, requiredness, default/null semantics, statuses/errors, authorization, ordering/pagination, caching, idempotency, timing and consistency where relevant. Identical structure alone does not prove compatibility.
3. [Required] Breaking changes require a user-confirmed migration contract covering affected consumers, transition period or version/dual-path boundary, completion and rollback outcomes. Use relevant consumer/contract evidence; disclose unverified consumers.
4. [Default] Prefer compatible extension through optional capabilities where practical; do not preserve unsafe or erroneous behavior solely for nominal compatibility.
