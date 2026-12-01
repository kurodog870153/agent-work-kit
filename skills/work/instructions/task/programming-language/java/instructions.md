---
name: "Java constraints and preferences"
description: "Use for Java TASKs with affected type, platform, compatibility or implementation conventions; not applicable to non-Java work."
metadata:
  tags:
    - java
---

# Java constraints and preferences

1. [Required] Preserve the target module's actual JDK, compilation release, build system and architecture unless a change is approved. For changes affecting version compatibility, establish an exact or uniquely derived compatible baseline using project-locked and first-party evidence; record material version decisions, not routine command details. Do not add another build system or change generated artifacts by hand. Where a generator affects the deliverable, preserve its authoritative inputs and verify actual regenerated outputs.
2. [Required] Declare collections using the highest interface expressing the necessary operations and semantics: Iterable for iteration, Collection for general operations, Set for uniqueness, List for indexing or required list semantics, Map for key/value contracts. Use interfaces available in the target JDK; narrow for actual ordering, concurrency or framework needs. Do not downcast merely to recover required operations. Preserve existing public and binding contracts, and favor compatibility when external callers are unknown.
3. [Required] Use java.time types according to meaning: LocalDate for date-only, LocalDateTime for zone-free date-time, and the appropriate time-only, instant, offset or zoned type. Confirm time source, zone, representation and round-trip conversion at affected API, serialization and database boundaries where material. Date-only and zone-free values are not interchangeable with instants.
4. [Required] Preserve type, null, exception, serialization and concurrency contracts; do not hide failures with raw types, unchecked casts or swallowed exceptions. Resource ownership, closure and cancellation must fit actual lifecycle boundaries.
5. [Default] Follow project style for local var, explicit types and Lombok; do not rewrite untouched code. Evaluate Lombok-specific guidance only when the condition below applies.

## References

| Reference | Load condition |
| --- | --- |
| `lombok.md` | The affected Java source uses Lombok, or the requirement explicitly proposes introducing it. |
