---
name: "Software development integrity"
description: "Use when software implementation, maintenance, refactoring, defect correction, builds or automated software verification are affected."
metadata:
  tags:
    - software-development
    - implementation-integrity
    - automated-testing
    - verification-integrity
---

# Software development integrity

1. [Required] Implement confirmed behavior across applicable input and state space; do not hard-code expected results, special-case test fixtures or substitute incomplete functionality merely to satisfy verification.
2. [Required] Preserve type, validation, security, resource and behavioral guarantees; do not bypass protections, suppress unresolved correctness diagnostics, weaken build configurations or disable required runtime checks to pass.
3. [Required] Preserve failure semantics; do not convert failure into success, absence or defaults unless the authoritative contract defines that behavior.
4. [Required] Do not present stubs, mocks, placeholders, test-only implementations or unfinished execution paths as completed production functionality.
5. [Required] Modify generated artifacts through authoritative inputs and generation mechanisms; do not manually alter generated output or bypass generation merely to pass.
6. [Required] Identify affected behavior, including applicable normal, boundary, rejection and failure cases. Add or update automated tests for new or changed behavior, APIs and data contracts, or establish sufficient existing assertions. Deliver necessary tests with the implementation in the same logical change.
7. [Required] Defect corrections need regression checks capable of detecting the original defect and verifying the fix; behavior-preserving refactors need existing coverage review and gap closure. Use appropriate verification for nonbehavioral changes.
8. [Required] Derive expected results from authoritative requirements, specifications, independent reference results or mathematical properties, not solely from the implementation under test. Do not adjust expectations merely to match output. Establish representative violation detection where material.
9. [Required] Choose verification levels, fixtures, methods and order according to the project, affected behavior and risk. Prefer existing cases and helpers and cost-effective levels with sufficient behavioral coverage; avoid redundant verification while preserving distinct unit, integration, system and environmental responsibilities.
10. [Required] Use test doubles within their actual verification boundaries; mocks do not establish real integration, persistence, external communication or deployment behavior.
11. [Required] Do not disable, weaken, skip or postpone necessary checks to pass; remove obsolete checks only when their responsibility no longer applies or is demonstrably preserved.
12. [Recommended] Consider Red/Green for defects and testable changes; select approach and order according to actual project and risk. Not adopting it alone requires no exception approval.
13. [Required] If using Red/Green, Red demonstrates the intended gap through a reached assertion or reproducible check, not unrelated compilation, startup, setup or environment failure; Green demonstrates the corrected behavior; retain meaningful evidence.
14. [Required] Verify necessary assertions actually execute against affected implementation and applicable supported configurations. Distinguish compilation, static analysis, simulation, runtime and external integration evidence; report actual results.
15. [Required] If execution is blocked, still implement necessary automated checks that can be written. If a necessary check cannot be automated or executed, explain the concrete reason, any alternative evidence and remaining unverified behavior. Keep unmet verification conditions unresolved and follow applicable project and delivery requirements.
