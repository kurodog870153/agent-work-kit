---
name: "Web contracts"
description: "Use when HTTP or Web consumer contracts are affected; not applicable to work without Web boundaries."
metadata:
  tags:
    - web
    - http
---

# Web contracts

1. [Required] Preserve or define affected HTTP methods, paths, input meaning and validation, media types, status/error results, identity boundaries, caching and idempotency as applicable to consumer outcomes. Internal method success alone does not establish the Web boundary result.
2. [Required] Identify affected consumers and allowed compatibility or migration outcomes; use actual binding, serialization and error-handler behavior, not inferred responses. Capture material performance, security, accessibility or deployment constraints only where they affect the delivery.
