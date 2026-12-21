---
name: "CSS styling constraints"
description: "Use when CSS cascade, styling, responsive layout, visual tokens or affected accessibility styles are part of delivery."
metadata:
  tags:
    - css
    - responsive-layout
---

# CSS styling constraints

1. [Required] Preserve actual style architecture, cascade, scope, token sources and agreed design. Do not introduce broad overrides, new architecture or invented brand values to solve a local issue.
2. [Required] Preserve affected responsive layout across meaningful content lengths, viewports, zoom, themes and supported system preferences. Keep visible focus, contrast and state distinguishability; do not rely on color alone. Validate applicable overflow, motion, forced colors, print and assets against confirmed outcomes.
3. [Default] Prefer existing token, selector and layout conventions; avoid extensive important overrides or fixed dimensions that hide cascade or content-growth problems. Use explicit visual comparison criteria where automation cannot establish the outcome.
