module

public import AgentWorkKit.Work.Records
public import AgentWorkKit.Work.Planning

@[expose] public section

namespace AgentWorkKit.Work.Query

open Records

-- work-feature/query.rs (get_records, check_identity).
-- At this boundary decoding, integrity and identity checks are represented
-- by a typed reader. Projection is supplied by the selected root fields.
inductive VersionSelection where
  | latest | all | number (value : Nat)

def versions (latest : Nat) (selection : VersionSelection) : Option (List Nat) :=
  if latest = 0 then none else
  match selection with
  | .latest => some [latest]
  | .all => some ((List.range latest).map Nat.succ)
  | .number value => if 0 < value ∧ value ≤ latest then some [value] else none

def allowsDerived (kind : Kind) (version latest : Nat) : Bool :=
  decide (version = latest ∧ (kind = .discussion ∨ kind = .task))

inductive Error where
  | missing | invalidRecord | storage | unsupportedDerived | invalidRequest

def readSelected {Payload View : Type}
    (readChecked : Reference → Except Error Payload) (project : Payload → View)
    (derive : Payload → Except Error View) (withDerived : Bool)
    (key : Key) (latest : Nat) (selection : VersionSelection) : Except Error (List View) := do
  let some selected := versions latest selection | throw .missing
  selected.mapM fun version => do
    if withDerived && !allowsDerived key.kind version latest then
      throw .unsupportedDerived
    let payload ← readChecked ⟨key, version⟩
    if withDerived then derive payload else pure (project payload)

theorem fixed_version_is_exact (version latest : Nat) (positive : 0 < version)
    (existsVersion : version ≤ latest) :
    versions latest (.number version) = some [version] := by
  have nonempty : latest ≠ 0 := Nat.ne_of_gt (Nat.lt_of_lt_of_le positive existsVersion)
  simp [versions, nonempty, positive, existsVersion]

theorem historical_version_has_no_derived (kind : Kind) (version latest : Nat)
    (older : version < latest) : allowsDerived kind version latest = false := by
  simp [allowsDerived, Nat.ne_of_lt older]

theorem fixed_read_propagates_error {Payload View : Type}
    (readChecked : Reference → Except Error Payload) (project : Payload → View)
    (derive : Payload → Except Error View) (key : Key) (version latest : Nat)
    (positive : 0 < version) (existsVersion : version ≤ latest) (failure : Error)
    (checked : readChecked ⟨key, version⟩ = .error failure) :
    readSelected readChecked project derive false key latest (.number version) =
      .error failure := by
  simp [readSelected, fixed_version_is_exact version latest positive existsVersion, checked,
    List.mapM, List.mapM.loop, bind, Except.bind]

def checkedIdentity {Payload : Type}
    (reader : Reference → Except Error (Reference × Payload)) (requested : Reference) :
    Except Error Payload := do
  let (actual, payload) ← reader requested
  if actual.key = requested.key ∧ actual.version = requested.version then pure payload
  else .error .invalidRecord

theorem incompatible_identity_is_rejected {Payload : Type}
    (reader : Reference → Except Error (Reference × Payload)) (requested actual : Reference)
    (payload : Payload) (found : reader requested = .ok (actual, payload))
    (wrong : ¬ (actual.key = requested.key ∧ actual.version = requested.version)) :
    checkedIdentity reader requested = .error .invalidRecord := by
  simp [checkedIdentity, bind, Except.bind, found, wrong]

def collectChecked {Input View : Type} (reader : Input → Except Error (List View)) :
    List Input → Except Error (List View)
  | [] => .ok []
  | input :: rest => do
    let selected ← reader input
    let remaining ← collectChecked reader rest
    pure (selected ++ remaining)

def orderedIds (ids : List String) : List String :=
  (ids.mergeSort (· ≤ ·)).eraseDups

theorem ordered_ids_keep_membership (ids : List String) (id : String) :
    id ∈ orderedIds ids ↔ id ∈ ids := by
  simp [orderedIds, List.mem_eraseDups]

def readSelectedIds {View : Type} (readId : String → Except Error (List View))
    (ids : List String) : Except Error (List View) :=
  collectChecked readId (orderedIds ids)

theorem checked_collection_requires_every_read {Input View : Type}
    (reader : Input → Except Error (List View)) (inputs : List Input) (result : List View)
    (success : collectChecked reader inputs = .ok result) :
    ∀ input ∈ inputs, ∃ selected, reader input = .ok selected := by
  induction inputs generalizing result with
  | nil => simp
  | cons head tail ih =>
    cases headRead : reader head with
    | error failure => simp [collectChecked, bind, Except.bind, headRead] at success
    | ok selected =>
      cases tailRead : collectChecked reader tail with
      | error failure => simp [collectChecked, bind, Except.bind, headRead, tailRead] at success
      | ok remaining =>
        intro input included
        rcases List.mem_cons.mp included with equal | inTail
        · subst input
          exact ⟨selected, headRead⟩
        · exact ih remaining tailRead input inTail

theorem failed_selected_read_rejects_entire_query {View : Type}
    (reader : String → Except Error (List View)) (ids : List String) (id : String)
    (selected : id ∈ ids) (failure : Error) (failed : reader id = .error failure) :
    ∃ reported, readSelectedIds reader ids = .error reported := by
  cases outcome : readSelectedIds reader ids with
  | error reported => exact ⟨reported, rfl⟩
  | ok result =>
    obtain ⟨_, found⟩ :=
      checked_collection_requires_every_read reader (orderedIds ids) result outcome id
        ((ordered_ids_keep_membership ids id).mpr selected)
    rw [failed] at found
    contradiction

theorem missing_selected_id_rejects_entire_query {View : Type}
    (readId : String → Except Error (List View)) (id : String)
    (missing : readId id = .error .missing) :
    readSelectedIds readId [id] = .error .missing := by
  have singleton : orderedIds [id] = [id] := by
    simp only [orderedIds, List.mergeSort_singleton]
    rfl
  simp [readSelectedIds, singleton, collectChecked, missing, bind, Except.bind]

-- work-model/record.rs (CollectionScope). Every collection reports
-- references of one kind. The correction subject retains its own kind.
inductive Association where
  | tasksForDiscussion | tasksDependingOnTask | taskAcceptanceForTask
  | executionsForTask | requirementAcceptanceForDiscussion | correctionsForRecord

def memberKind : Association → Kind
  | .tasksForDiscussion | .tasksDependingOnTask => .task
  | .taskAcceptanceForTask => .taskAcceptance
  | .executionsForTask => .execution
  | .requirementAcceptanceForDiscussion => .requirementAcceptance
  | .correctionsForRecord => .correction

def validAnchor (association : Association) (anchor : Key) : Prop :=
  match association with
  | .tasksForDiscussion | .requirementAcceptanceForDiscussion => anchor.kind = .discussion
  | .tasksDependingOnTask | .taskAcceptanceForTask | .executionsForTask => anchor.kind = .task
  | .correctionsForRecord => anchor.kind ≠ .correction

def checkRelated (association : Association) (references : List Reference) :
    Except Error (List String) :=
  if references.all (fun ref => decide (ref.key.kind = memberKind association)) then
    .ok (references.map fun ref => ref.key.id)
  else .error .invalidRecord

theorem wrong_related_kind_is_rejected (association : Association)
    (references : List Reference) (ref : Reference) (included : ref ∈ references)
    (wrong : ref.key.kind ≠ memberKind association) :
    checkRelated association references = .error .invalidRecord := by
  have invalid : references.all (fun entry => decide (entry.key.kind = memberKind association)) =
      false := by
    cases equation : references.all (fun entry => decide (entry.key.kind = memberKind association))
    · rfl
    · exact False.elim (wrong (of_decide_eq_true (List.all_eq_true.mp equation ref included)))
  simp [checkRelated, invalid]

-- work-feature/query/relations.rs: relation direction and depth are chosen
-- before applying the stored status filter to the selected records.
inductive Direction where
  | prerequisites | dependents

def related (edge : String → String → Prop) (direction : Direction)
    (recursive : Bool) (anchor candidate : String) : Prop :=
  let source := match direction with
    | .prerequisites => anchor
    | .dependents => candidate
  let target := match direction with
    | .prerequisites => candidate
    | .dependents => anchor
  if recursive then Planning.Path edge source target else edge source target

def matchesFilters (filters : List (List (String → Prop))) (id : String) : Prop :=
  ∀ alternatives ∈ filters, ∃ accepts ∈ alternatives, accepts id

theorem reverse_direction_swaps_endpoints (edge : String → String → Prop)
    (recursive : Bool) (anchor candidate : String) :
    related edge .dependents recursive anchor candidate =
      related edge .prerequisites recursive candidate anchor := rfl

theorem direct_relation_is_reachable (edge : String → String → Prop)
    (anchor candidate : String) (direct : related edge .prerequisites false anchor candidate) :
    related edge .prerequisites true anchor candidate :=
  .direct direct

-- Relation traversal is evaluated before any status filtering.
def appliesTo (association : Association) (kind : Kind) (anchor : Key) : Prop :=
  kind = memberKind association ∧ validAnchor association anchor

-- work-model StoredRecord::belongs_to supplies these fields from the
-- latest checked record. Correction targets retain kind as well as ID.
structure AssociationFields where
  discussions : List String
  prerequisites : List String
  taskOwner : Option String
  discussionOwner : Option String
  correctionTarget : Option Key

def associated (association : Association) (anchor candidate : Key)
    (fields : AssociationFields) : Prop :=
  appliesTo association candidate.kind anchor ∧
  match association with
  | .tasksForDiscussion => anchor.id ∈ fields.discussions
  | .tasksDependingOnTask => anchor.id ∈ fields.prerequisites
  | .taskAcceptanceForTask | .executionsForTask => fields.taskOwner = some anchor.id
  | .requirementAcceptanceForDiscussion => fields.discussionOwner = some anchor.id
  | .correctionsForRecord => fields.correctionTarget = some anchor

theorem corrections_do_not_cross_target_kind (anchor target candidate : Key)
    (fields : AssociationFields) (pointsTo : fields.correctionTarget = some target)
    (different : target.kind ≠ anchor.kind) :
    ¬ associated .correctionsForRecord anchor candidate fields := by
  intro related
  have equal : target = anchor := Option.some.inj (pointsTo.symm.trans related.2)
  exact different (congrArg Key.kind equal)

structure ListSelection where
  discussionIds : List String
  taskIds : List String
  targetKind : Option Kind
  targetIds : List String
  dependencyIds : List String
  dependentIds : List String
  transitive : Bool
  status : Option String

def legalStatuses : Kind → List String
  | .discussion => ["open", "closed"]
  | .task => ["open", "completed", "retired"]
  | .execution => ["succeeded", "failed", "interrupted"]
  | _ => []

def validListSelection (kind : Kind) (selection : ListSelection) : Prop :=
  (selection.discussionIds ≠ [] → kind = .task ∨ kind = .requirementAcceptance) ∧
  (selection.taskIds ≠ [] → kind = .execution ∨ kind = .taskAcceptance) ∧
  (selection.dependencyIds ≠ [] ∨ selection.dependentIds ≠ [] ∨ selection.transitive = true →
    kind = .task) ∧
  (selection.transitive = true → selection.dependencyIds ≠ [] ∨ selection.dependentIds ≠ []) ∧
  (selection.targetKind.isSome ↔ selection.targetIds ≠ []) ∧
  (∀ target, selection.targetKind = some target → kind = .correction ∧ target ≠ .correction) ∧
  ∀ status, selection.status = some status → status ∈ legalStatuses kind

theorem transitive_filter_needs_anchor (kind : Kind) (selection : ListSelection)
    (transitive : selection.transitive = true)
    (noUpstream : selection.dependencyIds = []) (noDownstream : selection.dependentIds = []) :
    ¬ validListSelection kind selection := by
  intro valid
  have anchors := valid.2.2.2.1 transitive
  simp [noUpstream, noDownstream] at anchors

def latestStored {Payload : Type} (store : Store Payload) (key : Key) : Option Payload :=
  read store ⟨key, latest store key⟩

theorem latest_stored_agrees_with_fixed_read {Payload : Type} (store : Store Payload)
    (key : Key) (version : Nat) (current : latest store key = version) :
    latestStored store key = read store ⟨key, version⟩ := by
  simp [latestStored, current]

noncomputable def checkedTraversal (edge : String → String → Prop)
    (direction : Direction) (recursive : Bool) (anchors candidates : List String)
    (integrity : Prop) : Except Error (List String) := by
  classical
  exact if integrity then .ok (candidates.filter fun id =>
    decide (∃ anchor ∈ anchors, related edge direction recursive anchor id))
  else .error .invalidRecord

theorem invalid_traversal_fails_query (edge : String → String → Prop)
    (direction : Direction) (recursive : Bool) (anchors candidates : List String)
    (integrity : Prop) (invalid : ¬ integrity) :
    checkedTraversal edge direction recursive anchors candidates integrity = .error .invalidRecord :=
  by simp [checkedTraversal, invalid]

def traversalIntegrity (edge : String → String → Prop)
    (known : String → Prop) (direction : Direction) (recursive : Bool)
    (anchors : List String) : Prop :=
  let forward := related edge direction false
  let visited := fun id => id ∈ anchors ∨
    (recursive = true ∧ ∃ anchor ∈ anchors, Planning.Path forward anchor id)
  (∀ anchor ∈ anchors, known anchor) ∧
  (∀ source target, visited source → forward source target →
    known target ∧ source ≠ target ∧ ¬ forward target source) ∧
  (recursive = true → ∀ id, visited id → ¬ Planning.Path forward id id)

theorem missing_dependency_anchor_is_invalid (edge : String → String → Prop)
    (known : String → Prop) (direction : Direction) (recursive : Bool) (anchors : List String)
    (id : String) (selected : id ∈ anchors) (missing : ¬ known id) :
    ¬ traversalIntegrity edge known direction recursive anchors :=
  fun integrity => missing (integrity.1 id selected)

theorem cycle_from_recursive_anchor_is_invalid (edge : String → String → Prop)
    (known : String → Prop) (direction : Direction) (anchors : List String)
    (id : String) (selected : id ∈ anchors)
    (cycle : Planning.Path (related edge direction false) id id) :
    ¬ traversalIntegrity edge known direction true anchors :=
  fun integrity => integrity.2.2 rfl id (.inl selected) cycle

theorem all_filters_required (filters : List (List (String → Prop))) (id : String)
    (selected : matchesFilters filters id) (alternatives : List (String → Prop))
    (included : alternatives ∈ filters) : ∃ accepts ∈ alternatives, accepts id :=
  selected alternatives included

noncomputable def listRecords (kind : Kind) (selection : ListSelection)
    (relations : Except Error (List (List (String → Prop))))
    (latestStatus : String → Except Error (Option String)) (ids : List String) :
    Except Error (List String) := by
  classical
  exact if validListSelection kind selection then do
    let filters ← relations
    let selected := (orderedIds ids).filter fun id => decide (matchesFilters filters id)
    collectChecked (fun id => do
      let status ← latestStatus id
      pure (if selection.status.isNone || selection.status == status then [id] else [])) selected
  else .error .invalidRequest

theorem relation_errors_are_not_empty_lists (kind : Kind) (selection : ListSelection)
    (latestStatus : String → Except Error (Option String)) (ids : List String)
    (valid : validListSelection kind selection) (failure : Error) :
    listRecords kind selection (.error failure) latestStatus ids = .error failure := by
  simp [listRecords, valid, bind, Except.bind]

-- work-model/query.rs (RecordGetRequest) and contract-core/projection.rs.
-- The declared root fields are supplied by the schema of the selected kind.
inductive Projection where
  | all
  | selected (fields : List String)

def includesDerived (projection : Projection) : Bool :=
  match projection with
  | .all => false
  | .selected fields => fields.contains "derived"

def validProjection (rootFields : List String) (projection : Projection) : Prop :=
  match projection with
  | .all => True
  | .selected fields => ∀ field ∈ fields, field ∈ rootFields

def requestedRootFields (rootFields : List String) (projection : Projection) : List String :=
  ["id", "version"] ++
    match projection with
    | .all => rootFields.filter (· != "derived")
    | .selected fields => fields

def projectRoot {Value : Type} (fields : List String) (record : List (String × Value)) :
    List (String × Value) :=
  record.filter fun entry => fields.contains entry.1

theorem root_projection_keeps_fixed_fields (rootFields : List String) (projection : Projection) :
    "id" ∈ requestedRootFields rootFields projection ∧
      "version" ∈ requestedRootFields rootFields projection := by
  simp [requestedRootFields]

theorem root_projection_does_not_create_fields {Value : Type} (fields : List String)
    (record : List (String × Value)) (entry : String × Value)
    (projected : entry ∈ projectRoot fields record) : entry ∈ record := by
  exact (List.mem_filter.mp projected).1

theorem full_projection_excludes_derived : includesDerived .all = false := rfl

theorem invalid_root_field_rejected (rootFields fields : List String) (field : String)
    (selected : field ∈ fields) (unknown : field ∉ rootFields) :
    ¬ validProjection rootFields (.selected fields) :=
  fun valid => unknown (valid field selected)

noncomputable def getRecords {Value : Type}
    (rootFields : List String) (projection : Projection) (latestVersion : Key → Nat)
    (readChecked : Reference → Except Error (Reference × List (String × Value)))
    (derive : List (String × Value) → Except Error Value)
    (kind : Kind) (ids : List String) (selection : VersionSelection) :
    Except Error (List (List (String × Value))) := by
  classical
  let project := projectRoot (Value := Value) (requestedRootFields rootFields projection)
  exact if validProjection rootFields projection then
    readSelectedIds (fun id =>
      let key : Key := ⟨kind, id⟩
      readSelected (checkedIdentity readChecked) project
        (fun fields => (fun derived => project (fields ++ [("derived", derived)])) <$> derive fields)
        (includesDerived projection) key (latestVersion key) selection) ids
  else .error .invalidRequest

theorem invalid_projection_rejects_get {Value : Type}
    (rootFields : List String) (projection : Projection) (latestVersion : Key → Nat)
    (readChecked : Reference → Except Error (Reference × List (String × Value)))
    (derive : List (String × Value) → Except Error Value)
    (kind : Kind) (ids : List String) (selection : VersionSelection)
    (invalid : ¬ validProjection rootFields projection) :
    getRecords rootFields projection latestVersion readChecked derive kind ids selection =
      .error .invalidRequest := by
  simp [getRecords, invalid]

theorem derived_entry_preserves_projected_stored_fields {Value : Type}
    (fields : List String) (stored : List (String × Value)) (value : Value)
    (entry : String × Value) (included : entry ∈ projectRoot fields stored) :
    entry ∈ projectRoot fields (stored ++ [("derived", value)]) := by
  simp only [projectRoot, List.mem_filter] at included ⊢
  exact ⟨List.mem_append_left _ included.1, included.2⟩

-- work-feature/query.rs (counted_status, record_statistics). Counts are
-- emitted for each declared status, including statuses absent in the store.
def statusCounts {Status : Type} [DecidableEq Status] (declared actual : List Status) :
    List (Status × Nat) :=
  declared.map fun status => (status, (actual.filter fun item => decide (item = status)).length)

theorem status_counts_keep_declared_order {Status : Type} [DecidableEq Status]
    (declared actual : List Status) :
    (statusCounts declared actual).map Prod.fst = declared := by
  simp [statusCounts, List.map_map, Function.comp_def]

theorem empty_status_counts_are_zero {Status : Type} [DecidableEq Status]
    (declared : List Status) :
    statusCounts declared [] = declared.map (fun status => (status, 0)) := rfl

def executionStatus {Attempt Status : Type} (statusOf : Attempt → Status)
    (attempts : List Attempt) : Option Status :=
  attempts.getLast?.map statusOf

theorem execution_status_uses_latest_attempt {Attempt Status : Type}
    (statusOf : Attempt → Status) (earlier : List Attempt) (latestAttempt : Attempt) :
    executionStatus statusOf (earlier ++ [latestAttempt]) = some (statusOf latestAttempt) := by
  simp [executionStatus]

structure Statistics where
  hasRecords : Bool
  total : Nat
  counts : List (String × Nat)

def statistics (kind : Kind) (ids : List String)
    (latestStatus : String → Except Error (Option String)) : Except Error Statistics := do
  let declared := legalStatuses kind
  let distinct := orderedIds ids
  let statuses ← collectChecked (fun id => do
    let status ← latestStatus id
    match status with
    | some value => if value ∈ declared then .ok [value] else .error .invalidRecord
    | none => if declared.isEmpty then .ok [] else .error .invalidRecord) distinct
  pure ⟨!distinct.isEmpty, distinct.length, statusCounts declared statuses⟩

theorem status_for_empty_store_includes_every_status (kind : Kind)
    (latestStatus : String → Except Error (Option String)) :
    statistics kind [] latestStatus = .ok
      ⟨false, 0, (legalStatuses kind).map (fun status => (status, 0))⟩ := by
  have empty : orderedIds [] = [] := by simp [orderedIds]
  simp [statistics, empty, collectChecked, bind, Except.bind, pure, Except.pure,
    empty_status_counts_are_zero]

-- work-feature/task/preview_query.rs. The read result and the computed
-- business conflict are independent. Derived is evaluated only on request.
structure PreviewView (Envelope Conflict : Type) where
  envelope : Envelope
  conflict : Option Conflict

def readPreview {Envelope Conflict : Type} (reader : String → Except Error Envelope)
    (derive : Envelope → Except Error (Option Conflict)) (id : String) (withDerived : Bool) :
    Except Error (PreviewView Envelope Conflict) := do
  let envelope ← reader id
  let conflict ← if withDerived then derive envelope else pure none
  pure ⟨envelope, conflict⟩

theorem preview_read_failure_is_propagated {Envelope Conflict : Type}
    (reader : String → Except Error Envelope) (derive : Envelope → Except Error (Option Conflict))
    (id : String) (withDerived : Bool) (failure : Error) (failed : reader id = .error failure) :
    readPreview reader derive id withDerived = .error failure := by
  simp [readPreview, bind, Except.bind, failed]

theorem preview_without_derived_keeps_exact_envelope {Envelope Conflict : Type}
    (reader : String → Except Error Envelope) (derive : Envelope → Except Error (Option Conflict))
    (id : String) (envelope : Envelope) (found : reader id = .ok envelope) :
    readPreview reader derive id false = .ok ⟨envelope, none⟩ := by
  simp [readPreview, bind, Except.bind, found, pure, Except.pure]

theorem preview_derivation_error_is_not_a_conflict {Envelope Conflict : Type}
    (reader : String → Except Error Envelope) (derive : Envelope → Except Error (Option Conflict))
    (id : String) (envelope : Envelope) (found : reader id = .ok envelope)
    (failure : Error) (failed : derive envelope = .error failure) :
    readPreview reader derive id true = .error failure := by
  simp [readPreview, bind, Except.bind, found, failed]

def getPreviews {Envelope Conflict : Type} (reader : String → Except Error Envelope)
    (derive : Envelope → Except Error (Option Conflict)) (ids : List String) (withDerived : Bool) :
    Except Error (List (PreviewView Envelope Conflict)) :=
  readSelectedIds (fun id => (fun item => [item]) <$> readPreview reader derive id withDerived) ids

theorem selected_missing_preview_fails_entire_get {Envelope Conflict : Type}
    (reader : String → Except Error Envelope) (derive : Envelope → Except Error (Option Conflict))
    (ids : List String) (id : String) (withDerived : Bool) (selected : id ∈ ids)
    (missing : reader id = .error .missing) :
    ∃ reported, getPreviews reader derive ids withDerived = .error reported := by
  apply failed_selected_read_rejects_entire_query _ ids id selected .missing
  simp [preview_read_failure_is_propagated reader derive id withDerived .missing missing,
    Functor.map, Except.map]

def previewChanges {Snapshot Change : Type}
    (read : Reference → Except Error Snapshot) (diff : Snapshot → Snapshot → Change)
    (before : Option Reference) (candidate : Option Snapshot) : Except Error (Option Change) :=
  match before, candidate with
  | some ref, some next => (fun prior => some (diff prior next)) <$> read ref
  | _, _ => .ok none

theorem preview_changes_use_pinned_before {Snapshot Change : Type}
    (read : Reference → Except Error Snapshot) (diff : Snapshot → Snapshot → Change)
    (before : Reference) (prior next : Snapshot) (found : read before = .ok prior) :
    previewChanges read diff (some before) (some next) = .ok (some (diff prior next)) := by
  simp [previewChanges, found, Functor.map, Except.map]

-- A selected root value is retained verbatim, including opaque nested data.
-- contract-core owns the concrete typed projection; no nested parser is modeled.
theorem selected_root_value_is_preserved {Value : Type} (fields : List String)
    (record : List (String × Value)) (entry : String × Value)
    (present : entry ∈ record) (selected : entry.1 ∈ fields) :
    entry ∈ projectRoot fields record := by
  simp [projectRoot, present, selected]

end AgentWorkKit.Work.Query
