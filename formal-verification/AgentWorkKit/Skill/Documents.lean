module

public import Mathlib.Data.List.Dedup
public import Mathlib.Data.List.Nodup

@[expose] public section

namespace AgentWorkKit.Skill.Documents

-- skill-model DocumentKind; operations/document.rs check_frontmatter,
-- collect_routes, parse_table, check_markers. These are abstract parsed facts,
-- not a second YAML/Markdown schema. Lexing, fences, BOM and UTF-8 stay tested.
inductive Kind where
  | instruction | reference | bootstrap | moduleBody
  deriving DecidableEq, Repr

inductive RouteKind where
  | reference | moduleBody
  deriving DecidableEq, Repr

def requiresMetadata : Kind → Bool
  | .instruction | .reference => true
  | _ => false

def declares : Kind → Option RouteKind
  | .instruction => some .reference
  | .bootstrap => some .moduleBody
  | _ => none

structure Metadata where
  closed : Bool
  nameNonempty : Bool
  descriptionNonempty : Bool
  tags : List String
  kebab : Bool
  deriving DecidableEq

def metadataOK (m : Metadata) : Bool :=
  m.closed && m.nameNonempty && m.descriptionNonempty &&
    !m.tags.isEmpty && decide m.tags.Nodup && m.kebab

structure Route where
  name : String
  directMarkdown : Bool
  conditionNonempty : Bool
  deriving DecidableEq

structure Table where
  kind : RouteKind
  singleHeading : Bool
  columnsAndSeparator : Bool
  rows : List Route
  deriving DecidableEq

def tableOK (kind : Kind) (t : Table) : Bool :=
  decide (declares kind = some t.kind) && t.singleHeading &&
    t.columnsAndSeparator && !t.rows.isEmpty &&
    decide (t.rows.map Route.name).Nodup &&
    t.rows.all (fun r => r.directMarkdown && r.conditionNonempty)

structure Item where
  markerCount : Nat
  leading : Bool
  parent : Bool
  deriving DecidableEq

def markerOK (item : Item) : Bool :=
  decide (item.markerCount ≤ 1) &&
    (if item.markerCount = 1 then item.leading else item.parent)

structure Document where
  kind : Kind
  metadata : Option Metadata
  tables : List Table
  items : List Item
  deriving DecidableEq

def documentOK (d : Document) : Bool :=
  (if requiresMetadata d.kind then d.metadata.any metadataOK else true) &&
    decide (d.tables.map Table.kind).Nodup &&
    d.tables.all (tableOK d.kind) && d.items.all markerOK

theorem required_metadata_cannot_be_missing (kind : Kind) (tables : List Table)
    (items : List Item) (required : requiresMetadata kind = true) :
    documentOK ⟨kind, none, tables, items⟩ = false := by
  simp [documentOK, required]

theorem duplicate_tags_rejected (m : Metadata) (bad : ¬ m.tags.Nodup) :
    metadataOK m = false := by simp [metadataOK, bad]

theorem empty_tags_rejected (m : Metadata) (empty : m.tags = []) :
    metadataOK m = false := by simp [metadataOK, empty]

theorem invalid_metadata_field_rejected (m : Metadata)
    (bad : m.closed = false ∨ m.nameNonempty = false ∨
      m.descriptionNonempty = false ∨ m.kebab = false) : metadataOK m = false := by
  rcases bad with h | h | h | h <;> simp [metadataOK, h]

theorem forbidden_routes_rejected (kind : Kind) (t : Table)
    (bad : declares kind ≠ some t.kind) : tableOK kind t = false := by
  simp [tableOK, bad]

theorem empty_route_table_rejected (kind : Kind) (t : Table) (empty : t.rows = []) :
    tableOK kind t = false := by simp [tableOK, empty]

theorem duplicate_route_names_rejected (kind : Kind) (t : Table)
    (bad : ¬ (t.rows.map Route.name).Nodup) : tableOK kind t = false := by
  simp [tableOK, bad]

theorem accepted_route_has_name_and_condition (kind : Kind) (t : Table) (r : Route)
    (valid : tableOK kind t = true) (member : r ∈ t.rows) :
    r.directMarkdown = true ∧ r.conditionNonempty = true := by
  simp only [tableOK, Bool.and_eq_true] at valid
  simpa using (List.all_eq_true.mp valid.2 r member)

theorem repeated_marker_rejected (i : Item) (repeated : 1 < i.markerCount) :
    markerOK i = false := by
  have h : ¬ i.markerCount ≤ 1 := Nat.not_le.mpr repeated
  simp [markerOK, h]

theorem leaf_without_marker_rejected : markerOK ⟨0, false, false⟩ = false := rfl

theorem nonleading_marker_rejected (parent : Bool) :
    markerOK ⟨1, false, parent⟩ = false := rfl

theorem group_may_omit_marker : markerOK ⟨0, false, true⟩ = true := rfl

theorem bootstrap_and_module_need_no_frontmatter :
    documentOK ⟨.bootstrap, none, [], [⟨1, true, false⟩]⟩ = true ∧
    documentOK ⟨.moduleBody, none, [], [⟨1, true, false⟩]⟩ = true := by decide

theorem valid_instruction_is_reachable :
    documentOK ⟨.instruction, some ⟨true, true, true, ["domain"], true⟩,
      [⟨.reference, true, true, [⟨"extra.md", true, true⟩]⟩],
      [⟨1, true, false⟩, ⟨0, false, true⟩]⟩ = true := by decide

theorem malformed_route_table_rejected (kind : Kind) (t : Table)
    (bad : t.singleHeading = false ∨ t.columnsAndSeparator = false) :
    tableOK kind t = false := by
  rcases bad with h | h <;> simp [tableOK, h]

theorem duplicate_route_sections_rejected (d : Document)
    (bad : ¬ (d.tables.map Table.kind).Nodup) : documentOK d = false := by
  simp [documentOK, bad]

theorem accepted_document_enforces_each_marker (d : Document) (i : Item)
    (member : i ∈ d.items) (valid : documentOK d = true) : markerOK i = true := by
  simp only [documentOK, Bool.and_eq_true] at valid
  exact List.all_eq_true.mp valid.2 i member

theorem accepted_document_enforces_each_route_table (d : Document) (t : Table)
    (member : t ∈ d.tables) (valid : documentOK d = true) : tableOK d.kind t = true := by
  simp only [documentOK, Bool.and_eq_true] at valid
  exact List.all_eq_true.mp valid.1.2 t member

-- validate.rs Report: every malformed/missing document and structural
-- violation is retained with its actual source. Directory read failure is a
-- command error and is not represented as a successful empty report.
structure Check where
  source : String
  valid : Bool
  deriving DecidableEq

def failures (checks : List Check) : List Check := checks.filter fun c => !c.valid

theorem invalid_source_is_locatable (checks : List Check) (c : Check)
    (member : c ∈ checks) (bad : c.valid = false) : c ∈ failures checks := by
  simp [failures, member, bad]

theorem validation_iff_every_check_passes (checks : List Check) :
    failures checks = [] ↔ ∀ c ∈ checks, c.valid = true := by
  simp [failures, List.filter_eq_nil_iff]

end AgentWorkKit.Skill.Documents
