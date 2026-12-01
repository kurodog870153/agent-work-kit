---
name: "Relational data constraints"
description: "Use when relational schema, migrations, SQL, indexes, data mapping or transactions are affected in any technology."
metadata:
  tags:
    - relational-data
    - data-consistency
---

# Relational data constraints

1. [Required] Establish the actual schema authority, migration mechanism, database/dialect and affected data lifecycle. Preserve schema contracts including identifiers, types, nullability, precision, uniqueness, defaults and referential behavior where affected; resolve conflicting authorities before changing them.
2. [Required] Migrations must account for existing data conversion, deployment ordering, locking/downtime, repeatability, partial failure and recovery. For destructive migration recovery or deletion, provide exact steps for the user to execute rather than performing them.
3. [Required] Bind SQL values and allowlist dynamic identifiers, sorts and fragments. Preserve uniqueness, null/not-found semantics, stable bounded pagination and large-data constraints. Choose indexes from actual query, selectivity, write-cost and database evidence.
4. [Required] Define material transaction ownership, isolation, write scope, affected row counts, concurrency and rollback/partial-success outcomes. Full-table update or delete requires explicitly approved scope, justification and protections. Connected database-specific migration, dialect, locks, query-plan or round-trip validation requires authorization before connecting or changing data, as defined by Execute; identify unverified target-specific risks when using offline or alternative validation.
5. [Default] Follow existing database-comment conventions; require comments as a formal constraint only when they carry material contract meaning.
