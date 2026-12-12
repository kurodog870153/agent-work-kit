module

public import AgentWorkKit.Skill.Resolution

@[expose] public section

namespace AgentWorkKit.Skill.Validation

open Hierarchy Resolution

-- validate.rs validate_all/validate_shared/walk/check_undeclared. Inventory
-- denotes directories returned by the checked store (including hollow nodes),
-- not a caller's chosen Runtime selection. Missing declared files are still
-- generated as required checks. Real traversal and entry-read errors remain
-- Rust IO tests, never fabricated as an empty successful inventory.
def fullSelection (e : Environment) (inventory : String → List Node)
    (skill : String) : Selection :=
  let selected : Selection := ⟨skill, inventory skill, []⟩
  {selected with references := (chain selected).flatMap fun owner =>
    (e.declaredReferences skill owner).map fun name => ⟨owner, name⟩}

def fullRequest (e : Environment) (inventory : String → List Node) : Request :=
  ⟨e.installed.map (fullSelection e inventory), e.declaredModules⟩

inductive Reason where
  | missingOrInvalid | undeclaredOrNotDirect | structure
  deriving DecidableEq, Repr

structure Issue where
  source : Source
  reason : Reason
  deriving DecidableEq, Repr

structure RouteEntry where
  source : Source
  directFile : Bool
  deriving DecidableEq

def validate (e : Environment) (inventory : String → List Node)
    (routeEntries : List RouteEntry) (structureFailures : List Source) : List Issue :=
  let needed := required e (fullRequest e inventory)
  ((needed.filter fun s => !e.checked s).map fun s => ⟨s, .missingOrInvalid⟩) ++
    ((routeEntries.filter fun entry =>
      !(entry.directFile && decide (entry.source ∈ needed))).map fun entry =>
        ⟨entry.source, .undeclaredOrNotDirect⟩) ++
    (structureFailures.map fun s => ⟨s, .structure⟩)

theorem every_required_invalid_source_is_reported (e : Environment)
    (inventory : String → List Node) (entries : List RouteEntry) (structural : List Source)
    (source : Source) (needed : source ∈ required e (fullRequest e inventory))
    (bad : e.checked source = false) :
    ⟨source, .missingOrInvalid⟩ ∈ validate e inventory entries structural := by
  simp only [validate, List.mem_append]
  exact Or.inl (Or.inl (List.mem_map.mpr ⟨source,
    by simp [needed, bad], rfl⟩))

theorem every_undeclared_route_is_reported (e : Environment)
    (inventory : String → List Node) (entries : List RouteEntry) (structural : List Source)
    (entry : RouteEntry) (present : entry ∈ entries)
    (bad : entry.source ∉ required e (fullRequest e inventory)) :
    ⟨entry.source, .undeclaredOrNotDirect⟩ ∈ validate e inventory entries structural := by
  simp only [validate, List.mem_append]
  exact Or.inl (Or.inr (List.mem_map.mpr ⟨entry,
    by simp [present, bad], rfl⟩))

theorem nondirect_route_entry_is_reported (e : Environment)
    (inventory : String → List Node) (entries : List RouteEntry) (structural : List Source)
    (entry : RouteEntry) (present : entry ∈ entries) (bad : entry.directFile = false) :
    ⟨entry.source, .undeclaredOrNotDirect⟩ ∈ validate e inventory entries structural := by
  simp only [validate, List.mem_append]
  exact Or.inl (Or.inr (List.mem_map.mpr ⟨entry,
    by simp [present, bad], rfl⟩))

theorem every_structure_error_is_reported (e : Environment)
    (inventory : String → List Node) (entries : List RouteEntry) (structural : List Source)
    (source : Source) (bad : source ∈ structural) :
    ⟨source, .structure⟩ ∈ validate e inventory entries structural := by
  simp only [validate, List.mem_append]
  exact Or.inr (List.mem_map.mpr ⟨source, bad, rfl⟩)

theorem declared_modules_are_checked_without_runtime_selection (e : Environment)
    (inventory : String → List Node) (name : String) (declared : name ∈ e.declaredModules) :
    ⟨e.installation, .shared, .moduleBody name⟩ ∈ required e (fullRequest e inventory) := by
  simp only [required, List.mem_cons, List.mem_append]
  exact Or.inl (Or.inr (List.mem_map.mpr ⟨name, declared, rfl⟩))

theorem declared_references_are_checked_without_runtime_selection (e : Environment)
    (inventory : String → List Node) (skill : String) (installed : skill ∈ e.installed)
    (owner : Node) (node : Node) (existsNode : node ∈ nodes ⟨skill, inventory skill, []⟩)
    (ancestor : owner <+: node) (name : String)
    (declared : name ∈ e.declaredReferences skill owner) :
    ⟨e.installation, .skill skill, .reference owner name⟩ ∈
      required e (fullRequest e inventory) := by
  have ownerIn : owner ∈ chain ⟨skill, inventory skill, []⟩ :=
    List.mem_flatMap.mpr ⟨node, existsNode, (ancestor_iff_prefix _ _).mpr ancestor⟩
  unfold required
  apply List.mem_cons_of_mem
  apply List.mem_append_right
  apply List.mem_flatMap.mpr
  refine ⟨fullSelection e inventory skill, List.mem_map.mpr ⟨skill, installed, rfl⟩, ?_⟩
  unfold branchSources
  apply List.mem_append_right
  apply List.mem_map.mpr
  refine ⟨⟨owner, name⟩, ?_, rfl⟩
  exact List.mem_flatMap.mpr ⟨owner, ownerIn, List.mem_map.mpr ⟨name, declared, rfl⟩⟩

theorem complete_installation_validation_is_reachable :
    validate witnessEnvironment (fun _ => []) [] [] = [] := by decide

end AgentWorkKit.Skill.Validation
