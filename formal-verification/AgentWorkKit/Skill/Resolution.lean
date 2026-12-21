module

public import AgentWorkKit.Skill.Hierarchy
public import AgentWorkKit.Skill.Documents

@[expose] public section

namespace AgentWorkKit.Skill.Resolution

open Hierarchy Documents

-- resolve.rs resolve/resolve_selection/Collector; loader.rs; FsStore boundary.
-- Identity is installation + independent boundary + relative address. Under
-- the checked physical/no-alias contract this identifies the real source;
-- equality is never inferred from a display name or body contents.
inductive Boundary where
  | shared | skill (name : String)
  deriving DecidableEq, Repr

inductive Address where
  | bootstrap | moduleBody (name : String)
  | instruction (node : Node) | reference (owner : Node) (name : String)
  deriving DecidableEq, Repr

structure Source where
  installation : Nat
  boundary : Boundary
  address : Address
  deriving DecidableEq, Repr

structure Reference where
  owner : Node
  name : String
  deriving DecidableEq, Repr

structure Selection where
  skill : String
  nodes : List Node
  references : List Reference
  deriving DecidableEq, Repr

structure Request where
  selections : List Selection
  modules : List String
  deriving DecidableEq, Repr

structure Environment where
  installation : Nat
  installed : List String
  declaredModules : List String
  declaredReferences : String → Node → List String
  nodeValid : Node → Bool
  -- Readability, plain-file, realpath, no alias, UTF-8/BOM, layout, kind and
  -- documentOK facts are checked by existing Rust IO/parser contracts.
  checked : Source → Bool

def nodes (s : Selection) : List Node := if s.nodes.isEmpty then [[]] else s.nodes

def chain (s : Selection) : List Node := (nodes s).flatMap ancestors

def selectionOK (e : Environment) (s : Selection) : Bool :=
  decide (s.skill ∈ e.installed) && (nodes s).all e.nodeValid &&
    s.references.all (fun r => decide (r.owner ∈ chain s ∧
      r.name ∈ e.declaredReferences s.skill r.owner))

def requestOK (e : Environment) (r : Request) : Bool :=
  !r.selections.isEmpty && decide (r.selections.map Selection.skill).Nodup &&
    r.selections.all (selectionOK e) &&
    r.modules.all (fun name => decide (name ∈ e.declaredModules))

def instruction (e : Environment) (skill : String) (node : Node) : Source :=
  ⟨e.installation, .skill skill, .instruction node⟩

def branchSources (e : Environment) (s : Selection) : List Source :=
  (chain s).map (instruction e s.skill) ++ s.references.map
    (fun r => ⟨e.installation, .skill s.skill, .reference r.owner r.name⟩)

def required (e : Environment) (r : Request) : List Source :=
  ⟨e.installation, .shared, .bootstrap⟩ ::
    (r.modules.map fun name => ⟨e.installation, .shared, .moduleBody name⟩) ++
    r.selections.flatMap (branchSources e)

-- Mathlib List.dedup keeps the last occurrence. Reverse on both sides keeps
-- the first occurrence, matching Collector insertion order, with reusable
-- nodup, membership, sublist and idempotence theorems.
def unique (sources : List Source) : List Source := sources.reverse.dedup.reverse

theorem unique_membership (sources : List Source) (s : Source) :
    s ∈ unique sources ↔ s ∈ sources := by simp [unique]

theorem unique_has_no_duplicates (sources : List Source) : (unique sources).Nodup := by
  exact List.nodup_reverse.mpr (List.nodup_dedup sources.reverse)

theorem unique_is_idempotent (sources : List Source) :
    unique (unique sources) = unique sources := by simp [unique]

theorem unique_preserves_order (sources : List Source) : List.Sublist (unique sources) sources := by
  simpa [unique] using (List.dedup_sublist sources.reverse).reverse

def resolve (e : Environment) (r : Request) : Option (List Source) :=
  if requestOK e r && (required e r).all e.checked then some (unique (required e r))
  else none

theorem resolve_success_iff (e : Environment) (r : Request) (result : List Source) :
    resolve e r = some result ↔ requestOK e r = true ∧
      (∀ s ∈ required e r, e.checked s = true) ∧ result = unique (required e r) := by
  simp [resolve, Bool.and_eq_true, List.all_eq_true, and_assoc,
    @eq_comm (List Source)]

theorem empty_selection_is_rejected (e : Environment) (modules : List String) :
    resolve e ⟨[], modules⟩ = none := by simp [resolve, requestOK]

theorem duplicate_skills_rejected (e : Environment) (r : Request)
    (duplicates : ¬ (r.selections.map Selection.skill).Nodup) : resolve e r = none := by
  simp [resolve, requestOK, duplicates]

theorem unknown_skill_rejected (e : Environment) (r : Request) (s : Selection)
    (member : s ∈ r.selections) (unknown : s.skill ∉ e.installed) :
    resolve e r = none := by
  have h : selectionOK e s = false := by simp [selectionOK, unknown]
  have bad : r.selections.all (selectionOK e) = false := by
    apply Bool.eq_false_iff.mpr
    intro all
    have := List.all_eq_true.mp all s member
    simp [h] at this
  simp [resolve, requestOK, bad]

theorem required_source_failure_rejects_whole_candidate (e : Environment) (r : Request)
    (s : Source) (member : s ∈ required e r) (failed : e.checked s = false) :
    resolve e r = none := by
  have bad : (required e r).all e.checked = false := by
    apply Bool.eq_false_iff.mpr
    intro all
    have := List.all_eq_true.mp all s member
    simp [failed] at this
  simp [resolve, bad]

theorem successful_resolution_contains_exactly_required (e : Environment) (r : Request)
    (result : List Source) (success : resolve e r = some result) (s : Source) :
    s ∈ result ↔ s ∈ required e r := by
  rw [(resolve_success_iff e r result).mp success |>.2.2]
  exact unique_membership _ _

theorem selected_ancestors_required (e : Environment) (r : Request) (s : Selection)
    (selected : s ∈ r.selections) (node : Node) (chosen : node ∈ nodes s)
    (parent : Node) (ancestor : parent <+: node) :
    instruction e s.skill parent ∈ required e r := by
  have h : parent ∈ chain s :=
    List.mem_flatMap.mpr ⟨node, chosen, (ancestor_iff_prefix _ _).mpr ancestor⟩
  unfold required
  apply List.mem_cons_of_mem
  apply List.mem_append_right
  exact List.mem_flatMap.mpr ⟨s, selected, List.mem_append_left _ (List.mem_map.mpr
    ⟨parent, h, rfl⟩)⟩

theorem empty_nodes_means_root (s : Selection) (empty : s.nodes = []) :
    chain s = [[]] := by simp [chain, nodes, empty, ancestors]

theorem reference_requires_selected_declaring_owner (e : Environment) (s : Selection)
    (r : Reference) (selected : r ∈ s.references) (valid : selectionOK e s = true) :
    r.owner ∈ chain s ∧ r.name ∈ e.declaredReferences s.skill r.owner := by
  simp only [selectionOK, Bool.and_eq_true] at valid
  exact of_decide_eq_true (List.all_eq_true.mp valid.2 r selected)

theorem undeclared_module_rejected (e : Environment) (r : Request) (name : String)
    (chosen : name ∈ r.modules) (undeclared : name ∉ e.declaredModules) :
    resolve e r = none := by
  have bad : r.modules.all (fun n => decide (n ∈ e.declaredModules)) = false := by
    apply Bool.eq_false_iff.mpr
    intro h
    have := List.all_eq_true.mp h name chosen
    simp [undeclared] at this
  simp [resolve, requestOK, bad]

theorem required_sources_stay_in_installation (e : Environment) (r : Request)
    (s : Source) (member : s ∈ required e r) : s.installation = e.installation := by
  simp only [required, List.mem_cons, List.mem_append, List.mem_map,
    List.mem_flatMap, branchSources] at member
  rcases member with (h | ⟨name, _, h⟩) | ⟨sel, _, h⟩
  · subst s; rfl
  · subst s; rfl
  · rcases h with ⟨node, _, h⟩ | ⟨ref, _, h⟩ <;> subst s <;> rfl

theorem same_name_in_different_installations_is_distinct (a b : Source)
    (different : a.installation ≠ b.installation) : a ≠ b := by
  intro h; exact different (congrArg Source.installation h)

theorem different_boundaries_are_distinct (a b : Source)
    (different : a.boundary ≠ b.boundary) : a ≠ b := by
  intro h; exact different (congrArg Source.boundary h)

theorem invalid_selection_rejected (e : Environment) (r : Request) (s : Selection)
    (selected : s ∈ r.selections) (bad : selectionOK e s = false) :
    resolve e r = none := by
  have h : r.selections.all (selectionOK e) = false := by
    apply Bool.eq_false_iff.mpr
    intro all
    have := List.all_eq_true.mp all s selected
    simp [bad] at this
  simp [resolve, requestOK, h]

theorem unselected_or_undeclared_reference_rejected (e : Environment) (r : Request)
    (s : Selection) (selected : s ∈ r.selections) (ref : Reference)
    (chosen : ref ∈ s.references)
    (bad : ¬ (ref.owner ∈ chain s ∧
      ref.name ∈ e.declaredReferences s.skill ref.owner)) : resolve e r = none := by
  apply invalid_selection_rejected e r s selected
  apply Bool.eq_false_iff.mpr
  intro valid
  exact bad (reference_requires_selected_declaring_owner e s ref chosen valid)

theorem invalid_node_rejected (e : Environment) (r : Request) (s : Selection)
    (selected : s ∈ r.selections) (node : Node) (chosen : node ∈ nodes s)
    (bad : e.nodeValid node = false) : resolve e r = none := by
  apply invalid_selection_rejected e r s selected
  have h : (nodes s).all e.nodeValid = false := by
    apply Bool.eq_false_iff.mpr
    intro valid
    have := List.all_eq_true.mp valid node chosen
    simp [bad] at this
  simp [selectionOK, h]

theorem successful_resolution_has_no_duplicates (e : Environment) (r : Request)
    (result : List Source) (success : resolve e r = some result) : result.Nodup := by
  rw [(resolve_success_iff e r result).mp success |>.2.2]
  exact unique_has_no_duplicates _

theorem shared_bootstrap_is_always_required (e : Environment) (r : Request) :
    ⟨e.installation, .shared, .bootstrap⟩ ∈ required e r := by simp [required]

theorem skill_instruction_comes_only_from_selected_chain (e : Environment) (r : Request)
    (skill : String) (node : Node)
    (member : instruction e skill node ∈ required e r) :
    ∃ s ∈ r.selections, s.skill = skill ∧ node ∈ chain s := by
  simpa [required, branchSources, instruction, eq_comm, and_assoc, and_left_comm,
    and_comm] using member

-- Source guards: these are raw, possibly-invalid observations, not an assumed
-- valid source set. A reader must establish all of them before checked=true.
structure SourceFacts where
  sameInstallation : Bool
  sameBoundary : Bool
  plainRelativePath : Bool
  physicalNoAlias : Bool
  readableRegularUtf8 : Bool
  expectedKind : Bool
  document : Document

def sourceOK (f : SourceFacts) : Bool :=
  f.sameInstallation && f.sameBoundary && f.plainRelativePath &&
    f.physicalNoAlias && f.readableRegularUtf8 && f.expectedKind && documentOK f.document

theorem unsafe_source_is_rejected (f : SourceFacts)
    (bad : f.sameInstallation = false ∨ f.sameBoundary = false ∨
      f.plainRelativePath = false ∨ f.physicalNoAlias = false ∨
      f.readableRegularUtf8 = false ∨ f.expectedKind = false ∨
      documentOK f.document = false) : sourceOK f = false := by
  rcases bad with h | h | h | h | h | h | h <;> simp [sourceOK, h]

theorem unsafe_required_source_rejects_resolution (e : Environment) (r : Request)
    (source : Source) (needed : source ∈ required e r) (facts : SourceFacts)
    (reader : e.checked source = sourceOK facts)
    (bad : facts.sameInstallation = false ∨ facts.sameBoundary = false ∨
      facts.plainRelativePath = false ∨ facts.physicalNoAlias = false ∨
      facts.readableRegularUtf8 = false ∨ facts.expectedKind = false ∨
      documentOK facts.document = false) : resolve e r = none := by
  exact required_source_failure_rejects_whole_candidate e r source needed
    (reader.trans (unsafe_source_is_rejected facts bad))

-- Legal nonempty model with two independent installed Skills; no Work
-- selection or cross-Skill inheritance is needed to activate Tooling.
def witnessEnvironment : Environment :=
  ⟨1, ["work", "tooling"], ["failure.md"],
    fun skill owner => if skill = "work" ∧ owner = ["technical", "programming-language", "java"] then ["lombok.md"] else [],
    fun _ => true, fun _ => true⟩

theorem leaf_and_reference_resolution_is_reachable :
    resolve witnessEnvironment
      ⟨[⟨"work", [["task"], ["technical", "programming-language", "java"]], [⟨["technical", "programming-language", "java"], "lombok.md"⟩]⟩], ["failure.md"]⟩ =
    some [⟨1, .shared, .bootstrap⟩, ⟨1, .shared, .moduleBody "failure.md"⟩,
      ⟨1, .skill "work", .instruction []⟩,
      ⟨1, .skill "work", .instruction ["task"]⟩,
      ⟨1, .skill "work", .instruction ["technical"]⟩,
      ⟨1, .skill "work", .instruction ["technical", "programming-language"]⟩,
      ⟨1, .skill "work", .instruction ["technical", "programming-language", "java"]⟩,
      ⟨1, .skill "work", .reference ["technical", "programming-language", "java"] "lombok.md"⟩] := by decide

theorem independent_skill_and_shared_dedup_are_reachable :
    resolve witnessEnvironment ⟨[⟨"tooling", [], []⟩, ⟨"work", [], []⟩], []⟩ =
    some [⟨1, .shared, .bootstrap⟩, ⟨1, .skill "tooling", .instruction []⟩,
      ⟨1, .skill "work", .instruction []⟩] ∧
    resolve witnessEnvironment ⟨[⟨"tooling", [], []⟩], []⟩ =
    some [⟨1, .shared, .bootstrap⟩, ⟨1, .skill "tooling", .instruction []⟩] := by decide

theorem missing_ancestor_rejects_while_independent_skill_remains_reachable :
    let broken := {witnessEnvironment with
      checked := fun source => decide (source ≠ ⟨1, .skill "work", .instruction ["technical"]⟩)}
    resolve broken ⟨[⟨"work", [["technical", "programming-language", "java"]], []⟩], []⟩ = none ∧
    resolve broken ⟨[⟨"tooling", [], []⟩], []⟩ =
      some [⟨1, .shared, .bootstrap⟩, ⟨1, .skill "tooling", .instruction []⟩] := by decide

theorem undeclared_and_unselected_references_are_reachable_rejections :
    resolve witnessEnvironment
      ⟨[⟨"work", [["technical", "programming-language", "java"]], [⟨["technical", "programming-language", "java"], "unknown.md"⟩]⟩], []⟩ = none ∧
    resolve witnessEnvironment
      ⟨[⟨"work", [["execute"]], [⟨["technical", "programming-language", "java"], "lombok.md"⟩]⟩], []⟩ = none := by decide

end AgentWorkKit.Skill.Resolution
