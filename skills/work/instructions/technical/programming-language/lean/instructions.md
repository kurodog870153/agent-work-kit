---
name: "Lean constraints and preferences"
description: "Use when Lean definitions, dependent types, executable behavior, proofs or toolchain compatibility are affected; not applicable to non-Lean work."
metadata:
  tags:
    - lean
    - dependent-types
    - proof-integrity
---

# Lean constraints and preferences

1. [Required] Preserve lean-toolchain, Lake, dependency revisions and build targets unless confirmed; use available declarations/features.
2. [Default] Reuse authoritative definitions and predicates; introduce new definitions for distinct semantics, necessary abstraction or established reuse.
3. [Default] Inductive types for alternatives/recursive data, structures for named fields, subtypes/dependent types for material constraints; encode invariants where practically beneficial.
4. [Required] Distinguish logical propositions and executable computation; establish computational decidability when needed; classical decidability/noncomputable definitions are not executable decision procedures.
5. [Required] Preserve numeric, equality, ordering and conversion semantics; account for Nat, Int, fixed-width integer, BitVec and other representations; do not change behavior to simplify proofs.
6. [Default] Before nontrivial proofs search suitable definitions, lemmas and theorems in project, Lean Core, Std and existing libraries including Mathlib; use available declaration/proof search; no needless duplicate results.
7. [Default] Appropriate imports, module boundaries and maintainable proofs; prefer theorem applications, rewriting, simplification and established automation to unnecessary manual derivations.
8. [Default] Scope simp attributes, automation and proof-resource increases; avoid unnecessary global simplification, unrestricted search or resource increases merely to evade proof-design issues.
9. [Required] Required total recursion needs structural recursion or valid well-founded termination; no partial, unsafe or unfinished termination proofs to bypass totality/logical behavior.
10. [Required] Preserve intended semantics and laws of instances, coercions and overloads; no alternative instances, notation or local definitions merely to make invalid propositions provable.
11. [Required] Completed proofs must not depend directly or transitively on sorryAx, unfinished placeholders or unapproved axioms; verify actual elaborated statements and relevant definitions, not only names/notation.
12. [Required] No bypassing kernel validation, weakening proof-integrity checks or concealing logical trust dependencies.
13. [Required] Evaluate native evaluation and compiler-dependent mechanisms under accepted trust policy and actual Lean version; prefer kernel-validated mechanisms when extra trust is unnecessary.
14. [Required] Establish required logical/executable correspondence for implemented_by, extern, unsafe or other execution substitutions; proof guarantees do not automatically extend to substituted implementations.
15. [Required] Build affected declarations and targets; audit required theorems with #print axioms or equivalent and transitive dependencies against accepted trust policy; independent statement comparison/additional checking when assurance requires; build success and no visible sorry are insufficient.
