module

public import AgentWorkKit.Skill.Incremental
public import Mathlib.Data.Finset.Union

@[expose] public section

namespace AgentWorkKit.Skill.Obligations

-- Sources: skills/shared/bootstrap.md Instruction discovery and loading;
-- ai-maintainer-instructions/skills/architecture.md Instruction Strength;
-- instructions/global-instructions.md applicability/conflict rules.
-- These are reviewed semantic clauses, not a Markdown parser or a runtime
-- policy engine. Action identity and applicability are supplied by the Host's
-- source review. Equal keys mean the SAME obligation, not merely equal text.
inductive Strength where
  | required | defaultRule | recommended
  deriving DecidableEq, Repr

inductive Mode where
  | require | forbid | permit
  deriving DecidableEq, Repr

structure Clause where
  action : String
  mode : Mode
  strength : Strength
  applicable : Bool
  deriving DecidableEq, Repr

structure ExceptionEvidence where
  basis : Bool
  reason : Bool
  impact : Bool
  deriving DecidableEq

def justified (e : ExceptionEvidence) : Bool := e.basis && e.reason && e.impact

def binding (c : Clause) (e : ExceptionEvidence) : Bool :=
  c.applicable && match c.strength with
    | .required => true
    | .defaultRule => !justified e
    | .recommended => false

theorem required_cannot_be_excused (c : Clause) (e : ExceptionEvidence)
    (strength : c.strength = .required) : binding c e = c.applicable := by
  simp [binding, strength]

theorem default_deviation_needs_basis_reason_and_impact (c : Clause) (e : ExceptionEvidence)
    (strength : c.strength = .defaultRule) (applies : c.applicable = true) :
    binding c e = false ↔ e.basis = true ∧ e.reason = true ∧ e.impact = true := by
  simp [binding, strength, applies, justified, and_assoc]

theorem recommendations_are_discretionary (c : Clause) (e : ExceptionEvidence)
    (strength : c.strength = .recommended) : binding c e = false := by
  simp [binding, strength]

theorem nonapplicable_clause_adds_no_duty (c : Clause) (e : ExceptionEvidence)
    (absent : c.applicable = false) : binding c e = false := by simp [binding, absent]

-- Source union preserves independent branches and deduplicates semantic
-- clauses. Global Instructions are optional; enabling them adds their clauses
-- without establishing a new precedence or suppressing Runtime requirements.
def collect (sources : List Resolution.Source)
    (meaning : Resolution.Source → Finset Clause) (globalEnabled : Bool)
    (globalClauses : Finset Clause) : Finset Clause :=
  sources.toFinset.biUnion meaning ∪ if globalEnabled then globalClauses else ∅

theorem collected_iff (sources : List Resolution.Source)
    (meaning : Resolution.Source → Finset Clause) (enabled : Bool)
    (globalClauses : Finset Clause) (c : Clause) :
    c ∈ collect sources meaning enabled globalClauses ↔
      (∃ s ∈ sources, c ∈ meaning s) ∨ (enabled = true ∧ c ∈ globalClauses) := by
  cases enabled <;> simp [collect]

theorem source_order_does_not_grant_precedence (a b : List Resolution.Source)
    (same : a.Perm b) (meaning : Resolution.Source → Finset Clause)
    (enabled : Bool) (globalClauses : Finset Clause) :
    collect a meaning enabled globalClauses = collect b meaning enabled globalClauses := by
  ext c
  simp only [collected_iff]
  simp [same.mem_iff]

theorem repeated_source_preserves_obligations (s : Resolution.Source)
    (sources : List Resolution.Source) (meaning : Resolution.Source → Finset Clause)
    (enabled : Bool) (globalClauses : Finset Clause) :
    collect (s :: s :: sources) meaning enabled globalClauses =
      collect (s :: sources) meaning enabled globalClauses := by simp [collect]

theorem independent_branches_compose (a b : List Resolution.Source)
    (meaning : Resolution.Source → Finset Clause) :
    collect (a ++ b) meaning false ∅ =
      collect a meaning false ∅ ∪ collect b meaning false ∅ := by
  ext c
  simp [collected_iff, or_and_right, exists_or]

theorem switching_keeps_exactly_the_new_obligations (e : Resolution.Environment)
    (active next : Resolution.Request) (sources : List Resolution.Source)
    (delta : Incremental.Delta) (valid : Resolution.resolve e next = some sources)
    (switched : Incremental.switch e active next = some delta)
    (meaning : Resolution.Source → Finset Clause) (enabled : Bool) (globalClauses : Finset Clause) :
    collect (delta.reused ++ delta.added) meaning enabled globalClauses =
      collect sources meaning enabled globalClauses := by
  ext c
  simp only [collected_iff]
  have membership := Incremental.replacement_reconstructs_exact_next e active next
    sources delta valid switched
  constructor
  · rintro (⟨s, hs, hc⟩ | global)
    · exact .inl ⟨s, (membership s).mp hs, hc⟩
    · exact .inr global
  · rintro (⟨s, hs, hc⟩ | global)
    · exact .inl ⟨s, (membership s).mpr hs, hc⟩
    · exact .inr global

def requiredActions (clauses : Finset Clause) (exceptions : Clause → ExceptionEvidence)
    (mode : Mode) : Finset String :=
  (clauses.filter fun c => binding c (exceptions c) && decide (c.mode = mode)).image Clause.action

def compatible (clauses : Finset Clause) (exceptions : Clause → ExceptionEvidence) : Prop :=
  Disjoint (requiredActions clauses exceptions .require)
    (requiredActions clauses exceptions .forbid)

def conforms (clauses : Finset Clause) (exceptions : Clause → ExceptionEvidence)
    (performed : Finset String) : Prop :=
  requiredActions clauses exceptions .require ⊆ performed ∧
    Disjoint performed (requiredActions clauses exceptions .forbid)

-- Existence is constructed from positive duties, rather than postulating that
-- a loaded set is consistent. Permit clauses do not override prohibitions.
theorem compatible_iff_a_conforming_choice_exists (clauses : Finset Clause)
    (exceptions : Clause → ExceptionEvidence) :
    compatible clauses exceptions ↔ ∃ performed, conforms clauses exceptions performed := by
  constructor
  · intro h
    exact ⟨_, Finset.Subset.refl _, h⟩
  · rintro ⟨performed, covers, avoids⟩
    exact avoids.mono_left covers

def noException : ExceptionEvidence := ⟨false, false, false⟩

def contradictory : Finset Clause :=
  {⟨"write", .require, .required, true⟩, ⟨"write", .forbid, .required, true⟩}

theorem opposite_mandatory_duties_are_rejected :
    ¬ compatible contradictory (fun _ => noException) := by
  unfold compatible contradictory requiredActions binding noException
  decide

theorem permissions_cannot_cancel_a_prohibition :
    ¬ conforms {⟨"write", .permit, .required, true⟩,
      ⟨"write", .forbid, .required, true⟩} (fun _ => noException) {"write"} := by
  unfold conforms requiredActions binding noException
  decide

theorem global_is_optional_and_cannot_erase_runtime (sources : List Resolution.Source)
    (meaning : Resolution.Source → Finset Clause) (globalClauses : Finset Clause) :
    collect sources meaning false globalClauses = collect sources meaning false ∅ ∧
    collect sources meaning false ∅ ⊆ collect sources meaning true globalClauses := by
  simp [collect]

-- Loading checks source provenance and structure; Host review separately
-- establishes conditions and semantic consistency. No cached old fallback.
noncomputable def adopt (e : Resolution.Environment) (request : Resolution.Request)
    (meaning : Resolution.Source → Finset Clause) (enabled : Bool)
    (globalClauses : Finset Clause) (exceptions : Clause → ExceptionEvidence)
    (sourceApplies : Resolution.Source → Bool) : Option (Finset Clause) := by
  classical
  exact match Resolution.resolve e request with
    | none => none
    | some sources =>
      let clauses := collect sources meaning enabled globalClauses
      if sources.all sourceApplies && decide (compatible clauses exceptions)
        then some clauses else none

theorem adoption_needs_applicability_and_semantic_consistency
    (e : Resolution.Environment) (request : Resolution.Request)
    (meaning : Resolution.Source → Finset Clause) (enabled : Bool)
    (globalClauses result : Finset Clause) (exceptions : Clause → ExceptionEvidence)
    (sourceApplies : Resolution.Source → Bool)
    (accepted : adopt e request meaning enabled globalClauses exceptions sourceApplies = some result) :
    compatible result exceptions ∧ ∃ sources, Resolution.resolve e request = some sources ∧
      (∀ s ∈ sources, sourceApplies s = true) ∧
      result = collect sources meaning enabled globalClauses := by
  classical
  cases resolved : Resolution.resolve e request with
  | none => simp [adopt, resolved] at accepted
  | some sources =>
    simp only [adopt, resolved] at accepted
    split at accepted
    · rename_i allowed
      cases accepted
      simp only [Bool.and_eq_true, decide_eq_true_eq] at allowed
      exact ⟨allowed.2, sources, rfl, List.all_eq_true.mp allowed.1, rfl⟩
    · simp at accepted

theorem valid_sources_do_not_prove_consistency :
    Resolution.resolve Resolution.witnessEnvironment
      ⟨[⟨"tooling", [], []⟩], []⟩ ≠ none ∧
    adopt Resolution.witnessEnvironment ⟨[⟨"tooling", [], []⟩], []⟩
      (fun _ => contradictory) false ∅ (fun _ => noException) (fun _ => true) = none := by
  have resolved : Resolution.resolve Resolution.witnessEnvironment
      ⟨[⟨"tooling", [], []⟩], []⟩ = some
        [⟨1, .shared, .bootstrap⟩, ⟨1, .skill "tooling", .instruction []⟩] := by decide
  constructor
  · rw [resolved]; decide
  · simp [adopt, resolved, collect, opposite_mandatory_duties_are_rejected]

end AgentWorkKit.Skill.Obligations
