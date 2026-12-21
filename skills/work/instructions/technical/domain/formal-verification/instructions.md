---
name: "Formal verification constraints"
description: "Use when formal specifications, models, correctness properties, proofs or model checking are required or materially affected; not applicable solely because a particular language or tool is used."
metadata:
  tags:
    - formal-verification
    - specification-integrity
    - proof-obligations
---

# Formal verification constraints

1. [Required] Map guarantees to authoritative requirements and formal properties; distinguish modeled behavior, properties and environment assumptions; declaration/theorem counts do not establish coverage.
2. [Required] Define relevant state, input, output and transition semantics independently of properties; identify abstraction boundaries and excluded behavior; do not abstract away necessary behavior.
3. [Required] Distinguish valid, invalid and reachable states; operation/transition models cover applicable success, rejection, failure, state preservation, partial effects and recovery.
4. [Required] For inductive invariants establish initialization, transition preservation and implication of required property; use auxiliary invariants as needed; isolated examples do not establish reachable-state guarantees.
5. [Required] Distinguish safety, liveness, termination and other properties; state scheduling, fairness, environment and resource assumptions where progress depends on them; safety alone does not establish progress.
6. [Required] Assess applicable consistency, satisfiability, reachability and non-vacuity; feasible initial states and meaningful precondition instances; investigate contradictory assumptions and unreachable cases making properties trivially true.
7. [Required] Do not assume a guarantee directly or through equivalent premises except an explicitly established external obligation; distinguish construction-time guarantees, independently established properties and conditional results.
8. [Required] Preserve quantification, domains, conclusions and model semantics; no exclusion of required cases, strengthened assumptions, weakened properties or trivial predicates merely to pass.
9. [Required] For layered/abstract/compositional models establish refinement, abstraction or composition obligations; verify component assumptions and resulting system guarantees.
10. [Required] Identify trusted tools, logical/environmental assumptions and external components; distinguish verified behavior, assumptions and outstanding obligations.
11. [Required] Establish required model-to-implementation correspondence through equivalence, refinement, extraction, verified translation or behavioral evidence; examples/conformance tests do not establish unrestricted equivalence.
12. [Required] Investigate counterexamples against authoritative requirements; correct actual defect in model/specification/implementation, not exclude counterexamples to pass.
13. [Required] Where sensitivity is material establish detection of representative violations via counterexamples, negative cases, model variations or equivalent evidence; no same unverified model logic as sole independent oracle.
14. [Required] Reassess affected models, properties, assumptions and correspondence on requirement/implementation changes; replace verification only with demonstrated preservation of necessary guarantees; retain independent implementation/integration/environmental checks.
15. [Required] Obtain actual verification results; state bounds, abstractions, assumptions and explored scope; distinguish complete proofs, exhaustive finite checks, bounded checks, sampled checks, counterexamples, conditional and unfinished results; do not overclaim.
