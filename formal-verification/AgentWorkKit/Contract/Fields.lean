module

public import AgentWorkKit.Work.Query

@[expose] public section
namespace AgentWorkKit.Contract.Fields

-- Sources: projection.rs, discovery.rs field/tagged_fields/schema_dispatch,
-- schema.rs for_projected_array, and effective input/output discovery tests.
-- Values are opaque: projection cannot inspect or rewrite nested JSON.
abbrev project := @AgentWorkKit.Work.Query.projectRoot

noncomputable def select {Value : Type} (declared fixed requested : List String)
    (record : List (String × Value)) : Option (List (String × Value)) := by
  classical
  exact if ∀ f ∈ requested ++ fixed, f ∈ declared then
    some (project (requested ++ fixed) record) else none

theorem projection_preserves_exact_value {Value : Type} (fields : List String)
    (record : List (String × Value)) (entry : String × Value) :
    entry ∈ project fields record ↔ entry ∈ record ∧ entry.1 ∈ fields := by
  simp [project, Work.Query.projectRoot]

theorem projection_creates_no_unknown_field {Value : Type}
    (declared fixed requested : List String) (record result : List (String × Value))
    (h : select declared fixed requested record = some result) (entry : String × Value)
    (he : entry ∈ result) : entry ∈ record ∧ entry.1 ∈ declared := by
  classical
  unfold select at h
  split at h
  next valid =>
    cases h
    have p := (projection_preserves_exact_value _ _ _).mp he
    exact ⟨p.1, valid entry.1 p.2⟩
  next => contradiction

theorem unknown_requested_or_fixed_rejects_entire_projection {Value : Type}
    (declared fixed requested : List String) (record : List (String × Value)) (field : String)
    (h : field ∈ requested ++ fixed) (unknown : field ∉ declared) :
    select declared fixed requested record = none := by
  have invalid : ¬ ∀ f ∈ requested ++ fixed, f ∈ declared := fun v => unknown (v field h)
  simp only [select, ite_eq_right invalid]

theorem selected_nested_value_is_unchanged {Nested : Type} (value : Nested) :
    project ["nested"] [("nested", value)] = [("nested", value)] := by
  simp [project, Work.Query.projectRoot]

theorem projection_is_idempotent {Value : Type} (fields : List String)
    (record : List (String × Value)) : project fields (project fields record) = project fields record := by
  simp [project, Work.Query.projectRoot, List.filter_filter]

theorem projection_preserves_source_order {Value : Type} (fields : List String)
    (record : List (String × Value)) : (project fields record).Sublist record :=
  List.filter_sublist

def allFields (declared excluded : List String) : List String :=
  declared.filter fun f => !excluded.contains f

theorem all_excludes_derived (declared : List String) :
    "derived" ∉ allFields declared ["derived"] := by simp [allFields]

theorem explicit_derived_keeps_whole_value {Value : Type} (value : Value) :
    project ["derived"] [("derived", value)] = [("derived", value)] := by
  simp [project, Work.Query.projectRoot]

-- Required presence, null acceptance and omission default are independent.
-- Decoding and schema membership are supplied facts, not reimplemented parsers.
inductive Value (Payload : Type) where
  | null
  | payload (value : Payload)
  deriving DecidableEq

structure Field (Payload : Type) where
  required : Bool
  nullable : Bool
  defaultValue : Option (Value Payload)
  acceptsPayload : Payload → Prop

def accepts {P : Type} (field : Field P) : Value P → Prop
  | .null => field.nullable = true
  | .payload v => field.acceptsPayload v

def validPresence {P : Type} (field : Field P) : Option (Value P) → Prop
  | none => field.required = false
  | some value => accepts field value

def effectiveValue {P : Type} (field : Field P) (input : Option (Value P)) :
    Option (Value P) := input.or field.defaultValue

def defaultValid {P : Type} (field : Field P) : Prop :=
  ∀ value, field.defaultValue = some value → accepts field value

theorem required_field_rejects_absence {P : Type} (field : Field P)
    (required : field.required = true) : ¬ validPresence field none := by
  simp [validPresence, required]

theorem nullable_does_not_make_required_optional {P : Type} (acceptsP : P → Prop) :
    accepts (Field.mk true true none acceptsP) .null ∧
      ¬ validPresence (Field.mk true true none acceptsP) none := by
  simp [accepts, validPresence]

theorem optional_does_not_imply_nullable {P : Type} (acceptsP : P → Prop) :
    validPresence (Field.mk false false none acceptsP) none ∧
      ¬ accepts (Field.mk false false none acceptsP) .null := by
  simp [accepts, validPresence]

theorem explicit_null_default_differs_from_no_default {P : Type} (acceptsP : P → Prop) :
    effectiveValue (Field.mk false true (some .null) acceptsP) none = some .null ∧
      effectiveValue (Field.mk false true none acceptsP) none = none := by
  constructor <;> rfl

theorem supplied_value_overrides_default {P : Type} (field : Field P) (value : Value P) :
    effectiveValue field (some value) = some value := rfl

theorem invalid_default_rejected {P : Type} (field : Field P) (value : Value P)
    (present : field.defaultValue = some value) (invalid : ¬ accepts field value) :
    ¬ defaultValid field := fun h => invalid (h value present)

theorem input_output_presence_can_differ :
    validPresence (Field.mk false true none (fun _ : Nat => True)) none ∧
      ¬ validPresence (Field.mk true true none (fun _ : Nat => True)) none := by
  simp [validPresence]

-- Root requirements can be weakened by projection; nested value validity stays
-- the very same predicate. This does not claim arbitrary projected JSON satisfies
-- the original unprojected root schema.
def projectedValid {P : Type} (fixed : List String) (validNested : String → P → Prop)
    (record : List (String × P)) : Prop :=
  (∀ f ∈ fixed, ∃ value, (f, value) ∈ record) ∧
  ∀ entry ∈ record, validNested entry.1 entry.2

theorem projected_nested_constraints_unchanged {P : Type} (fixed : List String)
    (validNested : String → P → Prop) (record : List (String × P))
    (h : projectedValid fixed validNested record) (entry : String × P) (he : entry ∈ record) :
    validNested entry.1 entry.2 := h.2 entry he

theorem missing_fixed_identity_rejects {P : Type} (fixed : List String)
    (validNested : String → P → Prop) (record : List (String × P)) (f : String)
    (hf : f ∈ fixed) (missing : ∀ value, (f, value) ∉ record) :
    ¬ projectedValid fixed validNested record := by
  intro h
  obtain ⟨v, hv⟩ := h.1 f hf
  exact missing v hv

-- Constants and choices remain typed values, separate from presence. A null
-- constant is an actual constraint; absence of a constant is no such constraint.
def constantAccepts {P : Type} (constant : Option (Value P)) (value : Value P) : Prop :=
  ∀ c, constant = some c → value = c

theorem absent_constant_imposes_no_constraint {P : Type} (value : Value P) :
    constantAccepts none value := by simp [constantAccepts]

theorem explicit_null_constant_rejects_payload {P : Type} (value : P) :
    ¬ constantAccepts (some (.null : Value P)) (.payload value) := by
  simp [constantAccepts]

def choiceAccepts {P : Type} (choices : List (Value P)) (value : Value P) : Prop :=
  value ∈ choices

def publicChoices {P : Type} (choices : List (Value P)) : List (Value P) :=
  choices.filter fun value => match value with | .null => false | .payload _ => true

theorem public_choices_preserve_typed_payload {P : Type} (choices : List (Value P)) (value : P) :
    Value.payload value ∈ publicChoices choices ↔ choiceAccepts choices (.payload value) := by
  simp [publicChoices, choiceAccepts]

theorem null_is_not_a_public_nonnull_choice {P : Type} (choices : List (Value P)) :
    Value.null ∉ publicChoices choices := by simp [publicChoices]

theorem unknown_typed_choice_rejected {P : Type} (choices : List (Value P)) (value : Value P)
    (h : value ∉ choices) : ¬ choiceAccepts choices value := h

theorem legal_and_illegal_projection_are_reachable :
    select ["id", "items"] ["id"] ["items"] [("id", 1), ("items", 7)] =
      some [("id", 1), ("items", 7)] ∧
    select ["id", "items"] ["id"] ["items.child"] [("id", 1), ("items", 7)] = none := by
  simp [select, project, Work.Query.projectRoot]

end AgentWorkKit.Contract.Fields
