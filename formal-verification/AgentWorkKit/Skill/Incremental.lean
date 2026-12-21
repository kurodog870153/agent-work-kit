module

public import AgentWorkKit.Skill.Resolution

@[expose] public section

namespace AgentWorkKit.Skill.Incremental

open Hierarchy Resolution

-- skill-feature/resolve.rs switch / plan_switch and skill-flow/run.rs switch.
-- The complete next set must validate. An invalid active set causes a full
-- context reset with no old body reuse, not rejection of a valid replacement.
-- Body reuse is conditional on Host applicability/freshness. SourceId is a
-- real path, not a content hash; these proofs do not claim unchanged text.
-- Transport is checked before these decoded Requests enter Flow; the switch
-- CLI tests cover one stdin input at most and rejection before reading.
structure Delta where
  reused : List Source
  added : List Source
  dropped : List Source
  reset : Bool
  deriving DecidableEq, Repr

def plan (active next : List Source) : Delta :=
  ⟨next.filter (fun s => decide (s ∈ active)),
    next.filter (fun s => decide (s ∉ active)),
    active.filter (fun s => decide (s ∉ next)), false⟩

def switch (e : Environment) (active next : Request) : Option Delta := do
  let new ← resolve e next
  pure (match resolve e active with
    | some old => plan old new
    | none => ⟨[], new, [], true⟩)

theorem reused_iff (active next : List Source) (s : Source) :
    s ∈ (plan active next).reused ↔ s ∈ next ∧ s ∈ active := by simp [plan]

theorem added_iff (active next : List Source) (s : Source) :
    s ∈ (plan active next).added ↔ s ∈ next ∧ s ∉ active := by simp [plan]

theorem dropped_iff (active next : List Source) (s : Source) :
    s ∈ (plan active next).dropped ↔ s ∈ active ∧ s ∉ next := by simp [plan]

theorem delta_reconstructs_exact_next_membership (active next : List Source) (s : Source) :
    s ∈ (plan active next).reused ++ (plan active next).added ↔ s ∈ next := by
  simp only [List.mem_append, reused_iff, added_iff]
  by_cases h : s ∈ active <;> simp [h]

theorem reused_and_added_are_disjoint (active next : List Source) (s : Source) :
    ¬ (s ∈ (plan active next).reused ∧ s ∈ (plan active next).added) := by
  rintro ⟨reused, added⟩
  exact ((added_iff active next s).mp added).2 ((reused_iff active next s).mp reused).2

theorem same_set_has_no_additions_or_drops (active : List Source) :
    plan active active = ⟨active, [], [], false⟩ := by
  simp [plan, List.filter_eq_self, List.filter_eq_nil_iff]

theorem invalid_next_has_no_old_fallback (e : Environment) (active next : Request)
    (bad : resolve e next = none) : switch e active next = none := by
  simp [switch, bad, Option.bind_eq_bind]

theorem invalid_active_resets_to_valid_next (e : Environment) (active next : Request)
    (new : List Source) (bad : resolve e active = none)
    (valid : resolve e next = some new) :
    switch e active next = some ⟨[], new, [], true⟩ := by
  simp [switch, bad, valid]

theorem valid_next_always_has_a_replacement (e : Environment) (active next : Request)
    (new : List Source) (valid : resolve e next = some new) :
    ∃ delta, switch e active next = some delta := by
  cases old : resolve e active <;> simp [switch, valid, old]

theorem replacement_reconstructs_exact_next (e : Environment) (active next : Request)
    (new : List Source) (delta : Delta) (valid : resolve e next = some new)
    (success : switch e active next = some delta) (s : Source) :
    s ∈ delta.reused ++ delta.added ↔ s ∈ new := by
  cases old : resolve e active with
  | none =>
    have eq := invalid_active_resets_to_valid_next e active next new old valid
    rw [eq] at success
    cases success
    simp
  | some sources =>
    simp [switch, valid, old] at success
    subst delta
    exact delta_reconstructs_exact_next_membership sources new s

theorem reset_never_reuses_old_bodies (e : Environment) (active next : Request)
    (delta : Delta) (success : switch e active next = some delta)
    (reset : delta.reset = true) : delta.reused = [] ∧ delta.dropped = [] := by
  cases new : resolve e next with
  | none => simp [switch, new] at success
  | some sources =>
    cases old : resolve e active with
    | none =>
      simp [switch, new, old] at success
      subst delta
      exact ⟨rfl, rfl⟩
    | some prior =>
      simp [switch, new, old] at success
      subst delta
      simp [plan] at reset

theorem invalid_old_source_recovery_is_reachable :
    let broken := {witnessEnvironment with
      checked := fun source => decide (source ≠ ⟨1, .skill "work", .instruction ["task"]⟩)}
    switch broken ⟨[⟨"work", [["task"]], []⟩], []⟩
      ⟨[⟨"tooling", [], []⟩], []⟩ =
        some ⟨[], [⟨1, .shared, .bootstrap⟩,
          ⟨1, .skill "tooling", .instruction []⟩], [], true⟩ ∧
    switch broken ⟨[⟨"tooling", [], []⟩], []⟩
      ⟨[⟨"work", [["task"]], []⟩], []⟩ = none := by decide

-- Host context reconstruction retains only valid, still-applicable bodies.
-- Equality below is explicit evidence, not implied by equal SourceId paths.
def materialize (active next : List Source) (cached current : Source → String) : List String :=
  next.map fun s => if s ∈ active then cached s else current s

theorem valid_body_reuse_reconstructs_current_context (active next : List Source)
    (cached current : Source → String)
    (safe : ∀ s ∈ (plan active next).reused, cached s = current s) :
    materialize active next cached current = next.map current := by
  apply List.map_congr_left
  intro s hs
  by_cases old : s ∈ active
  · simpa [old] using safe s ((reused_iff active next s).mpr ⟨hs, old⟩)
  · simp [old]

-- resolve_selection error scope depends on use, not only file identity:
-- an invalid selected leaf is Branch, the same node used as ancestor is
-- RootOrAncestor; Bootstrap affects every dependent Skill.
inductive Scope where
  | sharedBootstrap | rootOrAncestor | branch
  deriving DecidableEq, Repr

def failureScope (source : Source) (selectedLeaf : Node) : Scope :=
  match source.address with
  | .bootstrap => .sharedBootstrap
  | .instruction node =>
    if node = [] ∨ node ≠ selectedLeaf then .rootOrAncestor else .branch
  | _ => .branch

theorem bootstrap_failure_has_shared_scope (i : Nat) :
    failureScope ⟨i, .shared, .bootstrap⟩ [] = .sharedBootstrap := rfl

theorem root_failure_has_ancestor_scope (i : Nat) (skill : String) (leaf : Node) :
    failureScope ⟨i, .skill skill, .instruction []⟩ leaf = .rootOrAncestor := by
  simp [failureScope]

theorem nonleaf_failure_has_ancestor_scope (i : Nat) (skill : String)
    (node leaf : Node) (different : node ≠ leaf) :
    failureScope ⟨i, .skill skill, .instruction node⟩ leaf = .rootOrAncestor := by
  simp [failureScope, different]

theorem leaf_failure_has_branch_scope (i : Nat) (skill : String) (leaf : Node)
    (nonroot : leaf ≠ []) :
    failureScope ⟨i, .skill skill, .instruction leaf⟩ leaf = .branch := by
  simp [failureScope, nonroot]

theorem unrelated_bad_source_does_not_block (e : Environment) (r : Request)
    (checked : Source → Bool) (same : ∀ s ∈ required e r, checked s = e.checked s) :
    resolve {e with checked := checked} r = resolve e r := by
  have h : (required e r).all checked = (required e r).all e.checked :=
    by
      apply Bool.eq_iff_iff.mpr
      simp only [List.all_eq_true]
      constructor
      · intro h s hs
        rw [← same s hs]
        exact h s hs
      · intro h s hs
        rw [same s hs]
        exact h s hs
  exact congrArg (fun b => if requestOK e r && b then some (unique (required e r)) else none) h

-- Selection / policy failure is framed over an arbitrary Work state and
-- existing authorization. Policy selection supplies no operation authority.
-- Actual tool fitness, semantic consistency and applicability are Host facts.
def policyResult {Work Authority : Type} (work : Work) (authority : Authority)
    (e : Environment) (r : Request) : Work × Authority × Option (List Source) :=
  (work, authority, resolve e r)

theorem policy_selection_preserves_work_and_authority {Work Authority : Type}
    (work : Work) (authority : Authority) (e : Environment) (r : Request) :
    (policyResult work authority e r).1 = work ∧
      (policyResult work authority e r).2.1 = authority := ⟨rfl, rfl⟩

theorem sibling_policy_dimensions_compose_without_cross_inheritance :
    chain ⟨"tooling", [["interfaces", "mcp"], ["families", "serena"]], []⟩ =
      [[], ["interfaces"], ["interfaces", "mcp"],
       [], ["families"], ["families", "serena"]] ∧
    ["capabilities"] ∉ chain
      ⟨"tooling", [["interfaces", "mcp"], ["families", "serena"]], []⟩ := by decide

theorem replacement_is_reachable :
    switch witnessEnvironment ⟨[⟨"work", [["task"]], []⟩], []⟩
      ⟨[⟨"work", [["execute"]], []⟩], []⟩ =
    some ⟨[⟨1, .shared, .bootstrap⟩, ⟨1, .skill "work", .instruction []⟩],
      [⟨1, .skill "work", .instruction ["execute"]⟩],
      [⟨1, .skill "work", .instruction ["task"]⟩], false⟩ := by decide

-- The Host supplies the same applicable technical selection in both phases.
-- Scope change is separate from phase change; source validity still governs reuse.
theorem technical_sources_survive_phase_switch_and_leave_on_scope_change :
    let active : Request :=
      ⟨[⟨"work", [["task"], ["technical", "programming-language", "java"]],
        [⟨["technical", "programming-language", "java"], "lombok.md"⟩]⟩], []⟩
    let next : Request :=
      ⟨[⟨"work", [["execute"], ["technical", "programming-language", "java"]],
        [⟨["technical", "programming-language", "java"], "lombok.md"⟩]⟩], []⟩
    let ordinary : Request := ⟨[⟨"work", [["execute"]], []⟩], []⟩
    let technical : List Source :=
      [⟨1, .skill "work", .instruction ["technical"]⟩,
       ⟨1, .skill "work", .instruction ["technical", "programming-language"]⟩,
       ⟨1, .skill "work", .instruction ["technical", "programming-language", "java"]⟩,
       ⟨1, .skill "work", .reference ["technical", "programming-language", "java"] "lombok.md"⟩]
    switch witnessEnvironment active next =
      some ⟨[⟨1, .shared, .bootstrap⟩, ⟨1, .skill "work", .instruction []⟩] ++ technical,
        [⟨1, .skill "work", .instruction ["execute"]⟩],
        [⟨1, .skill "work", .instruction ["task"]⟩], false⟩ ∧
    switch witnessEnvironment next ordinary =
      some ⟨[⟨1, .shared, .bootstrap⟩, ⟨1, .skill "work", .instruction []⟩,
        ⟨1, .skill "work", .instruction ["execute"]⟩], [], technical, false⟩ := by decide

end AgentWorkKit.Skill.Incremental
