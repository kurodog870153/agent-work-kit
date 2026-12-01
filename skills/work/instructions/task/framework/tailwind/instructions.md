---
name: "Tailwind styling constraints"
description: "Use when affected styles use Tailwind; not applicable to non-Tailwind styling."
metadata:
  tags:
    - tailwind
    - utility-first
---

# Tailwind styling constraints

1. [Required] Preserve actual version syntax, CSS entry and configuration, themes, tokens, variants, prefix, dark mode and preflight behavior; do not change global behavior merely to apply a utility.
2. [Required] Dynamic classes must be discoverable by the actual content scanning or a justified explicit safelist; do not rely on unbounded concatenation. Verify affected utility and variant output in the real build.
3. [Required] Use arbitrary values only when existing tokens cannot express a confirmed requirement; manage reusable values through existing tokens. Do not add class-merge, variant or formatting dependencies merely to organize classes.
4. [Default] Preserve readable component responsibilities and state variants; extract helpers only when repetition, conditional composition or project conventions justify them.
