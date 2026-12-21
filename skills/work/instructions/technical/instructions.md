---
name: "Technical constraints and policies"
description: "Use when technical design, implementation, compatibility, safety or verification requirements materially affect the work, independently of formal planning or execution."
metadata:
  tags:
    - technical-policy
    - technical-constraints
---

# Technical constraints and policies

1. [Required] Determine applicable technical constraints from actual work, affected behavior, project configuration, established contracts and material risks; select all relevant branches and declared References independently of work phase. The Host establishes the complete necessary applicable selection; a valid resolved subset alone is not evidence of completeness.
2. [Required] Preserve confirmed technical requirements, supported environments and project contracts; do not introduce unnecessary dependencies, abstractions, architecture changes or unrelated refactoring merely to apply a technical preference. Confirm material changes to dependencies, build configuration, architecture or established contracts outside the agreed scope.
3. [Required] Preserve safety guarantees and trust boundaries; resolve underlying defects rather than bypassing protections. Obtain confirmation before materially reducing safety guarantees or expanding accepted trust; confirmation does not waive mandatory requirements.
4. [Required] Reassess applicable policies when scope, behavior, environment or material evidence changes; resolve incompatible constraints before dependent operations. Stop dependent operations on invalid required sources or unsatisfied mandatory requirements.
5. [Required] Apply policies within confirmed requirements and authorization; policy alone does not authorize work, change an approved specification or require formal records.
