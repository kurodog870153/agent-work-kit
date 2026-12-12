module

public import AgentWorkKit.Contract.Identity
public import AgentWorkKit.Contract.Boundary

@[expose] public section
namespace AgentWorkKit.Contract.Presentation

-- Sources: discovery.rs root/shape/tagged_fields/schema_dispatch and tests.
-- Parsed shapes, field definitions, descriptions and support checks are external
-- inspection facts; this models acceptance and public relations, not JSON Schema.
inductive Shape where
  | object | array | scalar
  deriving DecidableEq

def rootFields (shape : Shape) (fields : List String) : Option (List String) :=
  match shape with
  | .object => some fields
  | _ => none

theorem array_root_has_no_object_fields (fields : List String) :
    rootFields .array fields = none := rfl

theorem scalar_root_has_no_object_fields (fields : List String) :
    rootFields .scalar fields = none := rfl

theorem object_root_preserves_declared_fields (fields : List String) :
    rootFields .object fields = some fields := rfl

-- Arbitrary map keys are never declared field paths. Dynamic typed maps are
-- unsupported in public discovery, while schema.fields walks declared properties.
def fieldPaths (declared _arbitraryMapKeys : List String) : List String := declared

theorem map_keys_cannot_expand_field_paths (declared x y : List String) :
    fieldPaths declared x = fieldPaths declared y := rfl

structure Branch where
  tag : String
  required : List String
  permitted : List String
  deriving DecidableEq

def validBranches (branches : List Branch) : Prop :=
  branches ≠ [] ∧ (branches.map Branch.tag).Nodup ∧
  ∀ b ∈ branches, ∀ f ∈ b.required, f ∈ b.permitted

def branchAccepts (b : Branch) (present : List String) (closed : Bool) : Prop :=
  (∀ f ∈ b.required, f ∈ present) ∧
  (closed = true → ∀ f ∈ present, f ∈ b.permitted)

-- Shared definitions must agree across variants, as checked by tagged_fields.
def compatibleFields (definitions : List (String × Nat)) : Prop := Identity.compatible definitions

noncomputable def describeVariants (branches : List Branch) (definitions : List (String × Nat)) :
    Option (List Branch) := by
  classical
  exact if validBranches branches ∧ compatibleFields definitions then some branches else none

theorem duplicate_tags_reject (branches : List Branch) (definitions : List (String × Nat))
    (h : ¬ (branches.map Branch.tag).Nodup) : describeVariants branches definitions = none := by
  have invalid : ¬ (validBranches branches ∧ compatibleFields definitions) := fun v => h v.1.2.1
  simp only [describeVariants, ite_eq_right invalid]

theorem incompatible_variant_fields_reject (branches : List Branch)
    (definitions : List (String × Nat)) (h : ¬ compatibleFields definitions) :
    describeVariants branches definitions = none := by
  have invalid : ¬ (validBranches branches ∧ compatibleFields definitions) := fun v => h v.2
  simp only [describeVariants, ite_eq_right invalid]

theorem selected_variant_requires_its_fields (b : Branch) (present : List String) (closed : Bool)
    (h : branchAccepts b present closed) (f : String) (hf : f ∈ b.required) : f ∈ present := h.1 f hf

theorem closed_variant_rejects_unknown_field (b : Branch) (present : List String) (f : String)
    (hf : f ∈ present) (unknown : f ∉ b.permitted) : ¬ branchAccepts b present true :=
  fun h => unknown (h.2 rfl f hf)

def globallyRequired (branches : List Branch) (field : String) : Prop :=
  ∀ b ∈ branches, field ∈ b.required

theorem branch_specific_field_is_not_globally_required (branches : List Branch) (b : Branch)
    (hb : b ∈ branches) (field : String) (missing : field ∉ b.required) :
    ¬ globallyRequired branches field := fun h => missing (h b hb)

-- Dispatch names refer only to known Request or Artifact contracts, with one
-- kind per dispatch and distinct, required, non-null constant schema tags.
inductive Kind where
  | request | artifact | response
  deriving DecidableEq

structure Dispatch where
  id : String
  kind : Kind
  fixedRequiredNonNull : Bool
  deriving DecidableEq

def dispatchValid (known : String → Kind → Prop) (branches : List Dispatch) : Prop :=
  branches ≠ [] ∧ (branches.map Dispatch.id).Nodup ∧
  (∀ b ∈ branches, known b.id b.kind ∧ b.kind ≠ .response ∧ b.fixedRequiredNonNull = true) ∧
  ∀ a ∈ branches, ∀ b ∈ branches, a.kind = b.kind

noncomputable def dispatch (known : String → Kind → Prop) (branches : List Dispatch) :
    Option (List String) := by
  classical
  exact if dispatchValid known branches then some (branches.map Dispatch.id) else none

theorem unknown_dispatch_target_rejects (known : String → Kind → Prop) (branches : List Dispatch)
    (b : Dispatch) (hb : b ∈ branches) (unknown : ¬ known b.id b.kind) :
    dispatch known branches = none := by
  have invalid : ¬ dispatchValid known branches := fun v => unknown (v.2.2.1 b hb).1
  simp only [dispatch, ite_eq_right invalid]

theorem mixed_dispatch_kinds_reject (known : String → Kind → Prop) (branches : List Dispatch)
    (a b : Dispatch) (ha : a ∈ branches) (hb : b ∈ branches) (h : a.kind ≠ b.kind) :
    dispatch known branches = none := by
  have invalid : ¬ dispatchValid known branches := fun v => h (v.2.2.2 a ha b hb)
  simp only [dispatch, ite_eq_right invalid]

theorem invalid_schema_tag_rejects (known : String → Kind → Prop) (branches : List Dispatch)
    (b : Dispatch) (hb : b ∈ branches) (h : b.fixedRequiredNonNull = false) :
    dispatch known branches = none := by
  have invalid : ¬ dispatchValid known branches := by
    intro v
    have good := (v.2.2.1 b hb).2.2
    simp [h] at good
  simp only [dispatch, ite_eq_right invalid]

-- All source/definition support checks, including unused definitions, are
-- obligations. The reader computes these facts (descriptions, allowed shapes,
-- defaults, references, limits); false facts reject rather than being assumed.
structure Check where
  source : String
  passed : Bool
  deriving DecidableEq

def inspectAll (checks : List Check) : Bool := checks.all Check.passed

theorem unsupported_or_invalid_source_rejects (checks : List Check) (c : Check)
    (hc : c ∈ checks) (bad : c.passed = false) : inspectAll checks = false := by
  cases h : inspectAll checks
  · rfl
  · have good := List.all_eq_true.mp h c hc
    simp [bad] at good

theorem successful_inspection_checks_every_definition (checks : List Check)
    (h : inspectAll checks = true) (c : Check) (hc : c ∈ checks) : c.passed = true :=
  List.all_eq_true.mp h c hc

def metadataAllowed (descriptionSource : Bool) (field : String) : Bool :=
  descriptionSource && (field == "choices" || field == "default")

theorem arbitrary_json_metadata_not_a_business_shape (field : String) :
    metadataAllowed false field = false := rfl

theorem metadata_limited_to_choices_and_default (field : String)
    (h : metadataAllowed true field = true) : field = "choices" ∨ field = "default" := by
  simpa [metadataAllowed] using h

theorem variant_acceptance_and_refusal_are_reachable :
    branchAccepts ⟨"open", ["path"], ["path"]⟩ ["path"] true ∧
    ¬ branchAccepts ⟨"open", ["path"], ["path"]⟩ [] true ∧
    ¬ branchAccepts ⟨"close", [], []⟩ ["extra"] true := by
  simp [branchAccepts]

theorem valid_dispatch_is_reachable :
    dispatch (fun id kind => id = "record" ∧ kind = .artifact)
      [⟨"record", .artifact, true⟩] = some ["record"] := by
  simp [dispatch, dispatchValid]

end AgentWorkKit.Contract.Presentation
