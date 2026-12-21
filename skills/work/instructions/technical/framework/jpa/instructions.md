---
name: "JPA and Hibernate constraints"
description: "Use when affected flows actually use JPA or Hibernate; not applicable to non-JPA persistence."
metadata:
  tags:
    - jpa
    - hibernate
---

# JPA and Hibernate constraints

1. [Required] Preserve the actual provider, Persistence namespace, Repository and schema authority. Do not migrate javax/jakarta or add processors for unaffected flows. When static metamodel is necessary, align the processor with the provider/BOM and prove required generated classes are compiled; do not edit generated files or replace typed attributes with strings to bypass generation.
2. [Required] Preserve affected mapping, identifier, nullability, uniqueness, ownership, equality and lifecycle contracts. Preserve affected relationship cardinality, owning side, synchronization and key semantics. Use the minimum cascade required, orphanRemoval only for privately owned children, and do not expand global EAGER loading to hide N+1; establish query-count and representative-data evidence when relationship or large-data performance is material. Validate proxy, transient and persisted equality when affected.
3. [Default] Prefer string enum mapping or a confirmed converter, per-query fetch plans/projections for relationships, existing derived queries for simple conditions, Specification/Criteria for composed conditions and explicit JPQL/HQL for complex fixed queries. Use native queries or custom repositories where existing abstractions cannot meet an actual requirement; preserve dialect, mapping and count behavior.
4. [Required] Preserve unique results, not-found contracts, bounded stable pagination with a unique tie-breaker, and correct data/count behavior, especially collection fetch joins, native queries and projections. Preserve the actual business transaction boundary, lazy loading and conversion within it, rollback and conflict semantics; do not rely on Open Session in View to mask incorrect boundaries.
5. [Default] Prefer read-only transactions for applicable reads and optimistic versioning only where concurrency warrants it. Choose lock mode, ordering, timeout and conflict behavior according to actual consistency requirements.
6. [Required] Bulk DML and batching must preserve affected row scope, flush/clear and persistence-context consistency, versioning/listeners, auditing, tenancy, soft deletion and permissions. Do not infer batching from saveAll alone. Keep entity lifecycle independent of HTTP or security-framework context. Do not replace formal migrations with unapproved ddl-auto schema mutations.
