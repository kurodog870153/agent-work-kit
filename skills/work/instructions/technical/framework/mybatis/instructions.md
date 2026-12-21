---
name: "MyBatis and MyBatis-Plus constraints"
description: "Use when affected Mapper flows actually use MyBatis or MyBatis-Plus; not applicable to other data access."
metadata:
  tags:
    - mybatis
    - mybatis-plus
---

# MyBatis and MyBatis-Plus constraints

1. [Required] Identify the actual affected branch and preserve Mapper/statement, XML namespace, binding, result-map and transaction/session contracts. Do not mix plain MyBatis with MyBatis-Plus APIs or migrate flows because another module uses them.
2. [Required] Bind values using #{...}; never feed untrusted input to interpolation or raw SQL APIs. Do not pass Wrappers or SQL fragments from Controllers, RPC or other untrusted boundaries. Preserve allowlisted dynamic identifiers, sort and fragment behavior, null/empty IN/LIKE semantics, mappings, key generation and writeback.
3. [Required] Do not conceal duplicate single-record results through arbitrary LIMIT 1 or getOne(..., false). Preserve stable bounded pagination with a unique tie-breaker, count and layer-specific public contracts.
4. [Default] In MyBatis-Plus use BaseMapper where the existing architecture supports it; use IService/ServiceImpl only for an applicable Persistence Service layer, and prefer lambdaQuery for clear supported queries. Use custom Mapper/XML for justified complex queries; without an existing convention prefer Page for parameters and IPage for returns at the applicable layer. Do not add layers or break public contracts to apply these preferences.
5. [Required] Preserve affected pagination, tenancy, soft deletion, data permission, optimistic locking and full-table-protection interceptor behavior, including affected interceptor ordering and exclusions; custom SQL must not bypass controls. Multi-Mapper writes and batch/manual SqlSession operations must preserve actual session lifecycle, flush, transaction ownership, key writeback and failure/rollback boundaries.
