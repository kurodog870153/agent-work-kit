---
name: "TypeScript constraints"
description: "Use when TypeScript types, module or compiler contracts are affected; not applicable to plain JavaScript-only work."
metadata:
  tags:
    - typescript
    - type-safety
---

# TypeScript constraints

1. [Required] Preserve the actual compiler/module/type-source contracts, strictness and build configuration unless a material change is confirmed. Do not assume a gradual migration or stricter compiler settings are authorized.
2. [Required] Runtime inputs require trusted validation or guards; static assertions do not validate external data. Preserve generated type sources and regenerate from their authority rather than editing generated artifacts. Do not suppress type failures with any, non-null assertions, ignore comments or unsafe casts merely to pass checks.
3. [Default] Prefer inferable types, discriminated unions, unknown and precise interfaces.
4. [Required] Retain public type and affected consumer compatibility. Require actual typecheck and build evidence for affected compiler or public-type behavior, with other checks according to impact; editor diagnostics alone are insufficient.
