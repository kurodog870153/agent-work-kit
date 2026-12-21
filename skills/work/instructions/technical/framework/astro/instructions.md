---
name: "Astro rendering boundaries"
description: "Use when Astro routes, components, data fetching or rendering/deployment behavior is affected; not applicable to non-Astro work."
metadata:
  tags:
    - astro
    - islands-architecture
---

# Astro rendering boundaries

1. [Required] Preserve actual Astro version, adapter, integrations, routing, output and deployment contract. Do not change site-wide rendering mode to hide an issue; define affected build/request-time data and missing-data behavior.
2. [Default] Hydrate only interactions that need client JavaScript; preserve the actual framework, fallback and hydration requirements. Keep static content static when practical.
3. [Required] Preserve server-only and client-bundle boundaries, environment secrecy, metadata, content schemas and asset behavior. Actual typecheck or Astro check, build and affected-route evidence must demonstrate applicable rendering, hydration, dynamic paths, errors and deployment results.
