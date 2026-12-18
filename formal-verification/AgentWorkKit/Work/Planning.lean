module

public import AgentWorkKit.Work.Execution

@[expose] public section

namespace AgentWorkKit.Work.Planning

-- work-operations/task.rs (check_specification, validate_task_graph);
-- work-feature/task/plan.rs (coverage, safe_order, preflight).
structure Requirement where
  discussion : String
  version : Nat
  id : String
  deriving DecidableEq

def covered (scope taskCoverage formalResolutions : List Requirement) : Prop :=
  ∀ requirement ∈ scope, requirement ∈ taskCoverage ∨ requirement ∈ formalResolutions

theorem uncovered_scope_rejected (scope taskCoverage formalResolutions : List Requirement)
    (requirement : Requirement) (selected : requirement ∈ scope)
    (missingTask : requirement ∉ taskCoverage)
    (missingResolution : requirement ∉ formalResolutions) :
    ¬ covered scope taskCoverage formalResolutions := by
  intro complete
  exact (complete requirement selected).elim missingTask missingResolution

-- work-feature/task/plan.rs (coverage and candidate). Version and identity
-- are part of the selected scope, even when two discussions share an item ID.
def currentScope (currentVersion : String → Option Nat) (scope : List Requirement) : Prop :=
  scope.Nodup ∧ ∀ requirement ∈ scope,
    0 < requirement.version ∧ currentVersion requirement.discussion = some requirement.version

theorem stale_discussion_scope_rejected (currentVersion : String → Option Nat)
    (scope : List Requirement) (requirement : Requirement) (selected : requirement ∈ scope)
    (stale : currentVersion requirement.discussion ≠ some requirement.version) :
    ¬ currentScope currentVersion scope :=
  fun valid => stale (valid.2 requirement selected).2

structure DiscussionScope where
  discussion : String
  version : Nat
  selected : Option (List String)

def expandScope (requirementsAt : String → Nat → List String)
    (references : List DiscussionScope) : List Requirement :=
  references.flatMap fun ref =>
    (ref.selected.getD (requirementsAt ref.discussion ref.version)).map fun id =>
      ⟨ref.discussion, ref.version, id⟩

def validScopeSelection (currentVersion : String → Option Nat)
    (requirementsAt : String → Nat → List String) (references : List DiscussionScope) : Prop :=
  (references.map DiscussionScope.discussion).Nodup ∧
  ∀ ref ∈ references, 0 < ref.version ∧ currentVersion ref.discussion = some ref.version ∧
    ∀ ids, ref.selected = some ids →
      ids.Nodup ∧ ∀ id ∈ ids, id ∈ requirementsAt ref.discussion ref.version

theorem duplicate_discussion_scope_rejected (currentVersion : String → Option Nat)
    (requirementsAt : String → Nat → List String) (references : List DiscussionScope)
    (duplicate : ¬ (references.map DiscussionScope.discussion).Nodup) :
    ¬ validScopeSelection currentVersion requirementsAt references :=
  fun valid => duplicate valid.1

structure ScopedAcceptance where
  owner : String
  version : Nat
  -- This is the scope in which the historical conclusion is effective.
  scope : Requirement
  state : Execution.Effective
  citedTasks : List String

def acceptsResolution (requirement : Requirement) (acceptance : ScopedAcceptance)
    (latestVersion : Nat) (projectedState : Execution.Effective)
    (retiredByPlan : List String) : Prop :=
  acceptance.owner = requirement.discussion ∧ acceptance.version = latestVersion ∧
  acceptance.scope = requirement ∧ acceptance.state = .passed ∧ projectedState = .passed ∧
  ∀ id ∈ acceptance.citedTasks, id ∉ retiredByPlan

theorem retiring_cited_task_rejects_resolution (requirement : Requirement)
    (acceptance : ScopedAcceptance) (latestVersion : Nat) (projectedState : Execution.Effective)
    (retiredByPlan : List String) (id : String) (cited : id ∈ acceptance.citedTasks)
    (retired : id ∈ retiredByPlan) :
    ¬ acceptsResolution requirement acceptance latestVersion projectedState retiredByPlan :=
  fun valid => valid.2.2.2.2.2 id cited retired

def delivers {Deliverable Criterion : Type} (deliverables : List Deliverable)
    (criteria : List Criterion) (mapsTo : Deliverable → Criterion → Prop) : Prop :=
  ∀ deliverable ∈ deliverables, ∃ criterion ∈ criteria, mapsTo deliverable criterion

structure Item where
  id : String
  text : String

structure Criterion where
  item : Item
  deliverables : List String

structure PinnedDiscussion where
  id : String
  version : Nat
  requirements : List String
  constraints : List String
  decisions : List String

structure Specification where
  title : String
  goal : String
  deliverables : List Item
  constraints : List Item
  decisions : List Item
  criteria : List Criterion
  discussions : List PinnedDiscussion
  dependencies : List String

def validItems (nonblank : String → Prop) (items : List Item) : Prop :=
  (items.map Item.id).Nodup ∧ ∀ item ∈ items, nonblank item.id ∧ nonblank item.text

def validDiscussion (nonblank : String → Prop) (reference : PinnedDiscussion) : Prop :=
  0 < reference.version ∧
  ∀ ids ∈ [reference.requirements, reference.constraints, reference.decisions],
    ids.Nodup ∧ ∀ id ∈ ids, nonblank id

def validSpecification (nonblank : String → Prop) (taskId : String)
    (spec : Specification) : Prop :=
  nonblank spec.title ∧ nonblank spec.goal ∧
  spec.deliverables ≠ [] ∧ spec.criteria ≠ [] ∧ spec.discussions ≠ [] ∧
  (∀ items ∈ [spec.deliverables, spec.constraints, spec.decisions, spec.criteria.map Criterion.item],
    validItems nonblank items) ∧
  spec.dependencies.Nodup ∧ taskId ∉ spec.dependencies ∧
  (spec.discussions.map PinnedDiscussion.id).Nodup ∧
  (∀ reference ∈ spec.discussions, validDiscussion nonblank reference) ∧
  (∀ criterion ∈ spec.criteria, criterion.deliverables.Nodup ∧
    ∀ id ∈ criterion.deliverables, id ∈ spec.deliverables.map Item.id) ∧
  delivers spec.deliverables spec.criteria
    (fun item criterion => item.id ∈ criterion.deliverables)

theorem specification_needs_discussion (nonblank : String → Prop) (taskId : String)
    (spec : Specification) (missing : spec.discussions = []) :
    ¬ validSpecification nonblank taskId spec :=
  fun valid => valid.2.2.2.2.1 missing

theorem overall_criterion_does_not_cover_unmapped_deliverable
    (deliverables : List Item) (criteria : List Criterion) (item : Item)
    (present : item ∈ deliverables)
    (unmapped : ∀ criterion ∈ criteria, item.id ∉ criterion.deliverables) :
    ¬ delivers deliverables criteria (fun output criterion => output.id ∈ criterion.deliverables) := by
  intro covered
  obtain ⟨criterion, included, mapped⟩ := covered item present
  exact unmapped criterion included mapped

structure TaskNode where
  id : String
  status : Execution.TaskStatus
  dependencies : List String

def dependencyEdge (tasks : List TaskNode) (sourceId targetId : String) : Prop :=
  ∃ source ∈ tasks, ∃ target ∈ tasks,
    source.id = sourceId ∧ target.id = targetId ∧ targetId ∈ source.dependencies ∧
    source.status ≠ .retired ∧ target.status ≠ .retired

inductive Path (edge : String → String → Prop) : String → String → Prop where
  | direct {source target : String} : edge source target → Path edge source target
  | extend {source intermediate target : String} : edge source intermediate →
      Path edge intermediate target → Path edge source target

def validGraph (tasks : List TaskNode) : Prop :=
  (tasks.map TaskNode.id).Nodup ∧
  (∀ task ∈ tasks, task.status ≠ .retired →
    ∀ id ∈ task.dependencies, ∃ upstream ∈ tasks,
      upstream.id = id ∧ (task.status = .open → upstream.status ≠ .retired)) ∧
  (∀ id, ¬ Path (dependencyEdge tasks) id id)

theorem cycle_rejected (tasks : List TaskNode) (id : String)
    (cycle : Path (dependencyEdge tasks) id id) :
    ¬ validGraph tasks := fun valid => valid.2.2 id cycle

theorem known_prerequisite_required (tasks : List TaskNode) (task : TaskNode)
    (member : task ∈ tasks) (openTask : task.status = .open) (id : String)
    (dependency : id ∈ task.dependencies) (valid : validGraph tasks) :
    ∃ upstream ∈ tasks, upstream.id = id ∧ upstream.status ≠ .retired := by
  have active : task.status ≠ .retired := by rw [openTask]; decide
  obtain ⟨upstream, present, keyMatches, eligible⟩ :=
    valid.2.1 task member active id dependency
  exact ⟨upstream, present, keyMatches, eligible openTask⟩

structure Review (Candidate Dependencies : Type) where
  previewId : String
  candidate : Candidate
  dependencies : Dependencies

def approved {Candidate Dependencies : Type}
    (reviewed actual : Review Candidate Dependencies) : Prop :=
  reviewed.previewId = actual.previewId ∧ reviewed.candidate = actual.candidate ∧
    reviewed.dependencies = actual.dependencies

theorem changed_candidate_rejected {Candidate Dependencies : Type}
    (reviewed actual : Review Candidate Dependencies)
    (changed : reviewed.candidate ≠ actual.candidate) : ¬ approved reviewed actual :=
  fun approval => changed approval.2.1

theorem changed_dependency_rejected {Candidate Dependencies : Type}
    (reviewed actual : Review Candidate Dependencies)
    (changed : reviewed.dependencies ≠ actual.dependencies) : ¬ approved reviewed actual :=
  fun approval => changed approval.2.2

-- work-infrastructure/store.rs (check_dependencies_unlocked,
-- approved_unlocked, write_approved). A snapshot includes exact current
-- versions (including absence) and exact members of related collections.
structure Dependencies (Key Scope Member : Type) where
  versions : List (Key × Option Nat)
  collections : List (Scope × List Member)

def dependenciesMatch {Key Scope Member : Type} (reviewed : Dependencies Key Scope Member)
    (version : Key → Option Nat) (members : Scope → List Member) : Prop :=
  (∀ entry ∈ reviewed.versions, version entry.1 = entry.2) ∧
    (∀ entry ∈ reviewed.collections, members entry.1 = entry.2)

theorem unreviewed_changes_preserve_dependencies {Key Scope Member : Type}
    (reviewed : Dependencies Key Scope Member) (before after : Key → Option Nat)
    (beforeMembers afterMembers : Scope → List Member)
    (versionsAgree : ∀ entry ∈ reviewed.versions, after entry.1 = before entry.1)
    (collectionsAgree : ∀ entry ∈ reviewed.collections,
      afterMembers entry.1 = beforeMembers entry.1)
    (matched : dependenciesMatch reviewed before beforeMembers) :
    dependenciesMatch reviewed after afterMembers :=
  ⟨fun entry included => (versionsAgree entry included).trans (matched.1 entry included),
    fun entry included => (collectionsAgree entry included).trans (matched.2 entry included)⟩

theorem changed_reviewed_collection_rejects {Key Scope Member : Type}
    (reviewed : Dependencies Key Scope Member) (version : Key → Option Nat)
    (members : Scope → List Member) (entry : Scope × List Member)
    (included : entry ∈ reviewed.collections) (changed : members entry.1 ≠ entry.2) :
    ¬ dependenciesMatch reviewed version members :=
  fun matched => changed (matched.2 entry included)

-- Sources: CLI architecture §5 and work-infrastructure/store.rs
-- (save_preview, approved_unlocked) and work-operations/src/digest.rs. Entries
-- represent canonical payloads (candidate and reviewed dependencies). The
-- digest function binds the ID and the payload; distinguishing different
-- payloads by their digest is an external assumption, used explicitly below.
-- Validation represents checks under the store lock. Hashing, lock and IO
-- behavior remain external.
abbrev PreviewRegistry (Content : Type) := String → Option Content

def savePreview {Content : Type} [DecidableEq Content]
    (registry : PreviewRegistry Content) (digest : String → Content → String)
    (id : String) (expected : Option String) (content : Content) (validated : Bool) :
    Option (PreviewRegistry Content) :=
  if validated = true ∧ (registry id).map (digest id) = expected then
    if registry id = some content then some registry
    else some (fun other => if other = id then some content else registry other)
  else none

-- Models removal of a matching current entry (for example Apply cleanup).
def removePreview {Content : Type} (registry : PreviewRegistry Content)
    (digest : String → Content → String) (id expected : String) :
    Option (PreviewRegistry Content) :=
  if (registry id).map (digest id) = some expected then
    some (fun other => if other = id then none else registry other)
  else none

theorem preview_save_succeeds_exactly_when_valid_and_expected_matches
    {Content : Type} [DecidableEq Content] (registry : PreviewRegistry Content)
    (digest : String → Content → String) (id : String) (expected : Option String)
    (content : Content) (validated : Bool) :
    (∃ next, savePreview registry digest id expected content validated = some next) ↔
      validated = true ∧ (registry id).map (digest id) = expected := by
  unfold savePreview
  split
  · split <;> simp_all
  · simp_all

theorem saving_identical_preview_is_a_noop {Content : Type} [DecidableEq Content]
    (registry : PreviewRegistry Content) (digest : String → Content → String)
    (id : String) (content : Content) (current : registry id = some content) :
    savePreview registry digest id (some (digest id content)) content true = some registry ∧
      savePreview registry digest id (some (digest id content)) content false = none := by
  simp [savePreview, current]

theorem saving_preview_sets_only_its_entry {Content : Type} [DecidableEq Content]
    (registry next : PreviewRegistry Content) (digest : String → Content → String)
    (id : String) (expected : Option String) (content : Content) (validated : Bool)
    (saved : savePreview registry digest id expected content validated = some next) :
    next id = some content ∧ ∀ other ≠ id, next other = registry other := by
  unfold savePreview at saved
  split at saved
  · split at saved
    · cases saved
      exact ⟨by assumption, fun _ _ => rfl⟩
    · cases saved
      exact ⟨by simp, fun other distinct => by simp [distinct]⟩
  · simp at saved

theorem changed_content_rejects_previous_digest {Content : Type} [DecidableEq Content]
    (registry : PreviewRegistry Content) (digest : String → Content → String)
    (id : String) (old current replacement : Content) (present : registry id = some current)
    (distinguishes : Function.Injective (digest id)) (changed : old ≠ current)
    (validated : Bool) :
    savePreview registry digest id (some (digest id old)) replacement validated = none := by
  have different : digest id current ≠ digest id old :=
    fun equal => changed (distinguishes equal).symm
  simp [savePreview, present, different]

theorem removed_preview_is_absent_and_can_be_rebuilt {Content : Type} [DecidableEq Content]
    (registry cleared : PreviewRegistry Content) (digest : String → Content → String)
    (id : String) (old content : Content) (present : registry id = some old)
    (removed : removePreview registry digest id (digest id old) = some cleared) :
    cleared id = none ∧ (∀ other ≠ id, cleared other = registry other) ∧
      ∃ rebuilt, savePreview cleared digest id none content true = some rebuilt ∧
        (rebuilt id).map (digest id) = some (digest id content) := by
  simp [removePreview, present] at removed
  subst cleared
  refine ⟨by simp, fun other distinct => by simp [distinct], ?_⟩
  simp [savePreview]

-- No historical identity is allocated. Identical recreation has the same
-- digest, while a current nonempty entry rejects expected absence.
theorem content_cas_admits_identical_recreation_and_rejects_wrong_expectations :
    let digest := fun (id content : String) => id ++ content
    let empty : PreviewRegistry String := fun _ => none
    let first : PreviewRegistry String := fun id => if id = "a" then some "one" else none
    savePreview empty digest "a" none "one" true = some first ∧
      savePreview first digest "a" none "two" true = none ∧
      savePreview first digest "a" (some "atwo") "two" true = none ∧
      removePreview first digest "a" "atwo" = none ∧
      removePreview first digest "a" "aone" =
        some (fun id => if id = "a" then none else first id) ∧
      savePreview (fun id => if id = "a" then none else first id) digest "a" none "one" true =
        some first := by
  simp [savePreview, removePreview]
  funext other
  by_cases same : other = "a" <;> simp [same]

-- The order is a permutation of the pending writes. Every intermediate
-- graph is checked after applying exactly one candidate.
inductive SafeOrder {Graph Candidate : Type} (valid : Graph → Prop)
    (update : Graph → Candidate → Graph) : Graph → List Candidate → Graph → Prop where
  | done {graph : Graph} : valid graph → SafeOrder valid update graph [] graph
  | step {graph final : Graph} {candidate : Candidate} {remaining : List Candidate} :
      valid graph →
      SafeOrder valid update (update graph candidate) remaining final →
      SafeOrder valid update graph (candidate :: remaining) final

def hasSafePublication {Graph Candidate : Type} (valid : Graph → Prop)
    (update : Graph → Candidate → Graph) (graph : Graph) (pending : List Candidate) : Prop :=
  ∃ order final, order.Perm pending ∧ SafeOrder valid update graph order final

theorem safe_order_preserves_graph_validity {Graph Candidate : Type} (valid : Graph → Prop)
    (update : Graph → Candidate → Graph) (graph final : Graph) (order : List Candidate)
    (safe : SafeOrder valid update graph order final) : valid final := by
  induction safe with
  | done validGraph => exact validGraph
  | step _ _ ih => exact ih

theorem safe_order_checks_each_prefix {Graph Candidate : Type} (valid : Graph → Prop)
    (update : Graph → Candidate → Graph) (graph final : Graph) (order : List Candidate)
    (safe : SafeOrder valid update graph order final) (count : Nat) :
    valid ((order.take count).foldl update graph) := by
  induction safe generalizing count with
  | done validGraph => simpa using validGraph
  | step before _ ih =>
    cases count with
    | zero => exact before
    | succ previous => exact ih previous

theorem safe_single_publication {Graph Candidate : Type} (valid : Graph → Prop)
    (update : Graph → Candidate → Graph) (graph : Graph) (candidate : Candidate)
    (before : valid graph) (after : valid (update graph candidate)) :
    hasSafePublication valid update graph [candidate] :=
  ⟨[candidate], update graph candidate, List.Perm.refl _, .step before (.done after)⟩

-- work-feature/task/plan.rs (candidate, projected, review_plan).
structure TaskSnapshot where
  id : String
  version : Nat
  status : Execution.TaskStatus
  spec : Specification

def itemIds (spec : Specification) : List (List String) :=
  [spec.deliverables.map Item.id, spec.constraints.map Item.id, spec.decisions.map Item.id,
    spec.criteria.map (fun criterion => criterion.item.id)]

def preservesHistoricalIds (before after : Specification) (history : List TaskSnapshot) : Prop :=
  ∀ category : Fin 4, ∀ id ∈ (itemIds after)[category.val]!,
    id ∉ (itemIds before)[category.val]! →
    ∀ version ∈ history, id ∉ (itemIds version.spec)[category.val]!

def deliverableChanged (before after : Specification) (id : String) : Prop :=
  before.deliverables.find? (·.id == id) ≠ after.deliverables.find? (·.id == id)

def affectedCriterion (before after : Specification) (forced : List String)
    (criterion : Criterion) : Prop :=
  criterion ∉ before.criteria ∨
  (∃ deliverable ∈ criterion.deliverables, deliverableChanged before after deliverable) ∨
  criterion.item.id ∈ forced

structure Revision where
  reason : String
  forcedCriteria : List String
  affectedCriteria : List String
  requirements : List (String × Option String)

def validRevision (nonblank : String → Prop) (before after : Specification)
    (history : List TaskSnapshot) (revision : Revision) : Prop :=
  nonblank revision.reason ∧ preservesHistoricalIds before after history ∧
  (∀ id ∈ revision.forcedCriteria, id ∈ after.criteria.map (fun criterion => criterion.item.id)) ∧
  revision.affectedCriteria.Nodup ∧
  (∀ id, id ∈ revision.affectedCriteria ↔ ∃ criterion ∈ after.criteria,
    criterion.item.id = id ∧ affectedCriterion before after revision.forcedCriteria criterion) ∧
  revision.requirements.Nodup ∧
  (∀ impact ∈ revision.requirements, ∃ ref ∈ before.discussions ++ after.discussions,
    ref.id = impact.1 ∧ ∀ id, impact.2 = some id → nonblank id ∧ id ∈ ref.requirements) ∧
  (before ≠ after ∨ revision.affectedCriteria ≠ [] ∨ revision.requirements ≠ [])

theorem unchanged_unmapped_criterion_is_not_affected (before after : Specification)
    (forced : List String) (criterion : Criterion) (unchanged : criterion ∈ before.criteria)
    (unmapped : ∀ id ∈ criterion.deliverables, ¬ deliverableChanged before after id)
    (unforced : criterion.item.id ∉ forced) :
    ¬ affectedCriterion before after forced criterion := by
  rintro (modified | ⟨id, mapped, changed⟩ | explicit)
  · exact modified unchanged
  · exact unmapped id mapped changed
  · exact unforced explicit

inductive PlanItem where
  | create (candidate : TaskSnapshot)
  | revise (before : Nat) (candidate : TaskSnapshot) (revision : Revision)
  | retire (before : Nat) (candidate : TaskSnapshot) (reason : String)
  | keep (id : String) (version : Nat)

def PlanItem.id : PlanItem → String
  | .create candidate | .revise _ candidate _ | .retire _ candidate _ => candidate.id
  | .keep id _ => id

def PlanItem.write : PlanItem → Option TaskSnapshot
  | .create candidate | .revise _ candidate _ | .retire _ candidate _ => some candidate
  | .keep _ _ => none

def checkedCandidate (nonblank : String → Prop) (latestTask : String → Option TaskSnapshot)
    (history : String → List TaskSnapshot) : PlanItem → Prop
  | .create next =>
    latestTask next.id = none ∧ next.version = 1 ∧ next.status = .open ∧
    validSpecification nonblank next.id next.spec
  | .revise expected next revision =>
    ∃ prior, latestTask next.id = some prior ∧ prior.version = expected ∧
      prior.status ≠ .retired ∧ next.version = expected + 1 ∧ next.status = .open ∧
      validSpecification nonblank next.id next.spec ∧
      validRevision nonblank prior.spec next.spec (history next.id) revision
  | .retire expected next reason =>
    ∃ prior, latestTask next.id = some prior ∧ prior.version = expected ∧
      prior.status ≠ .retired ∧ next.version = expected + 1 ∧ next.status = .retired ∧
      next.spec = prior.spec ∧ nonblank reason
  | .keep id version => ∃ prior, latestTask id = some prior ∧ prior.version = version

theorem keep_requires_exact_current_version (nonblank : String → Prop)
    (latestTask : String → Option TaskSnapshot) (history : String → List TaskSnapshot)
    (id : String) (expected : Nat) (actual : TaskSnapshot)
    (current : latestTask id = some actual) (stale : actual.version ≠ expected) :
    ¬ checkedCandidate nonblank latestTask history (.keep id expected) := by
  rintro ⟨prior, found, version⟩
  rw [current] at found
  cases found
  exact stale version

theorem retired_task_cannot_be_revised (nonblank : String → Prop)
    (latestTask : String → Option TaskSnapshot) (history : String → List TaskSnapshot)
    (before after : TaskSnapshot) (revision : Revision)
    (found : latestTask after.id = some before) (retired : before.status = .retired) :
    ¬ checkedCandidate nonblank latestTask history (.revise before.version after revision) := by
  rintro ⟨prior, current, _, active, _⟩
  rw [found] at current
  cases current
  exact active retired

def projectTask (tasks : List TaskSnapshot) (next : TaskSnapshot) : List TaskSnapshot :=
  tasks.filter (fun task => task.id != next.id) ++ [next]

def graphOf (tasks : List TaskSnapshot) : List TaskNode :=
  tasks.map fun task => ⟨task.id, task.status, task.spec.dependencies⟩

def selectedTasks (observed : List TaskSnapshot) (items : List PlanItem) : List TaskSnapshot :=
  items.filterMap fun item =>
    match item with
    | .keep id version => observed.find? (fun task => task.id == id && task.version == version)
    | _ => item.write

def coversRequirement (basisUnchanged : PinnedDiscussion → Nat → Prop)
    (task : TaskSnapshot) (requirement : Requirement) : Prop :=
  task.status ≠ .retired ∧ ∃ ref ∈ task.spec.discussions,
    ref.id = requirement.discussion ∧ requirement.id ∈ ref.requirements ∧
    ref.version ≤ requirement.version ∧ basisUnchanged ref requirement.version

noncomputable def selectedCoverage (basisUnchanged : PinnedDiscussion → Nat → Prop)
    (scope : List Requirement) (tasks : List TaskSnapshot) : List Requirement := by
  classical
  exact scope.filter fun requirement =>
    decide (∃ task ∈ tasks, coversRequirement basisUnchanged task requirement)

theorem retired_task_cannot_supply_coverage (basisUnchanged : PinnedDiscussion → Nat → Prop)
    (task : TaskSnapshot) (requirement : Requirement) (retired : task.status = .retired) :
    ¬ coversRequirement basisUnchanged task requirement :=
  fun covered => covered.1 retired

inductive ReferencedItem where
  | requirement (id : String) | constraint (id : String) | decision (id : String)

def pinnedItems (reference : PinnedDiscussion) : List ReferencedItem :=
  reference.requirements.map ReferencedItem.requirement ++
    reference.constraints.map ReferencedItem.constraint ++
    reference.decisions.map ReferencedItem.decision

def basisCurrent (changesSince : String → Nat → Nat → List (List ReferencedItem))
    (reference : PinnedDiscussion) (version : Nat) : Prop :=
  ¬ Execution.directBasisChanged (pinnedItems reference)
    (changesSince reference.id reference.version version)

theorem restored_reference_still_requires_review
    (changesSince : String → Nat → Nat → List (List ReferencedItem))
    (reference : PinnedDiscussion) (version : Nat) (item : ReferencedItem)
    (pinned : item ∈ pinnedItems reference)
    (changedTwice : changesSince reference.id reference.version version = [[item], [item]]) :
    ¬ basisCurrent changesSince reference version := by
  intro current
  apply current
  rw [changedTwice]
  exact Execution.reversing_a_direct_change_does_not_erase_it item _ pinned

inductive ResolutionClaim where
  | deferred (decisionId : String)
  | alreadySatisfied (acceptanceId : String) (version : Nat)

structure PlannedResolution where
  requirement : Requirement
  claim : ResolutionClaim

structure ResolutionView where
  defers : Requirement → String → Prop
  acceptance : String → Requirement → Option ScopedAcceptance
  projected : List TaskSnapshot → String → Requirement → Execution.Effective

def validResolution (view : ResolutionView) (after : List TaskSnapshot)
    (resolution : PlannedResolution) : Prop :=
  match resolution.claim with
  | .deferred decision => view.defers resolution.requirement decision
  | .alreadySatisfied id version =>
    0 < version ∧ ∃ acceptance, view.acceptance id resolution.requirement = some acceptance ∧
      acceptsResolution resolution.requirement acceptance version
        (view.projected after id resolution.requirement)
        ((after.filter fun task => decide (task.status = .retired)).map TaskSnapshot.id)

def validPlan (nonblank : String → Prop) (observed : List TaskSnapshot)
    (history : String → List TaskSnapshot)
    (scope : List Requirement) (currentVersion : String → Option Nat)
    (knownRequirement : Requirement → Prop) (basisUnchanged : PinnedDiscussion → Nat → Prop)
    (resolutions : List PlannedResolution) (evidence : ResolutionView)
    (items : List PlanItem) : Prop :=
  let writes := items.filterMap PlanItem.write
  let projected := writes.foldl projectTask observed
  (items.map PlanItem.id).Nodup ∧
  (∀ item ∈ items, checkedCandidate nonblank
    (fun id => observed.find? (fun task => task.id == id)) history item) ∧
  currentScope currentVersion scope ∧
  (∀ requirement ∈ scope, knownRequirement requirement) ∧
  (resolutions.map PlannedResolution.requirement).Nodup ∧
  (∀ resolution ∈ resolutions, resolution.requirement ∈ scope ∧
    validResolution evidence projected resolution) ∧
  covered scope (selectedCoverage basisUnchanged scope (selectedTasks observed items))
    (resolutions.map PlannedResolution.requirement) ∧
  validGraph (graphOf projected) ∧
  hasSafePublication (fun tasks => validGraph (graphOf tasks)) projectTask observed writes

theorem duplicate_task_rejects_plan (nonblank : String → Prop) (observed : List TaskSnapshot)
    (history : String → List TaskSnapshot)
    (scope : List Requirement) (currentVersion : String → Option Nat)
    (knownRequirement : Requirement → Prop) (basisUnchanged : PinnedDiscussion → Nat → Prop)
    (resolutions : List PlannedResolution) (evidence : ResolutionView)
    (items : List PlanItem) (duplicates : ¬ (items.map PlanItem.id).Nodup) :
    ¬ validPlan nonblank observed history scope currentVersion knownRequirement
      basisUnchanged resolutions evidence items :=
  fun plan => duplicates plan.1

def checkedPlan (nonblank : String → Prop) (observed : List TaskSnapshot)
    (history : String → List TaskSnapshot) (references : List DiscussionScope)
    (currentVersion : String → Option Nat) (requirementsAt : String → Nat → List String)
    (checkedReference : PinnedDiscussion → Prop) (basisUnchanged : PinnedDiscussion → Nat → Prop)
    (resolutions : List PlannedResolution) (evidence : ResolutionView) (items : List PlanItem) :
    Prop :=
  validScopeSelection currentVersion requirementsAt references ∧
  (∀ task ∈ selectedTasks observed items, ∀ ref ∈ task.spec.discussions, checkedReference ref) ∧
  validPlan nonblank observed history (expandScope requirementsAt references) currentVersion
    (fun ref => ref.id ∈ requirementsAt ref.discussion ref.version) basisUnchanged
    resolutions evidence items

noncomputable def coverageRows (basisUnchanged : PinnedDiscussion → Nat → Prop)
    (scope : List Requirement) (tasks : List TaskSnapshot) :
    List (Requirement × List String) := by
  classical
  exact scope.map fun requirement => (requirement,
    (tasks.filter fun task => decide (coversRequirement basisUnchanged task requirement)).map
      TaskSnapshot.id)

theorem coverage_keeps_uncovered_rows (basisUnchanged : PinnedDiscussion → Nat → Prop)
    (scope : List Requirement) (tasks : List TaskSnapshot) :
    (coverageRows basisUnchanged scope tasks).map Prod.fst = scope := by
  simp [coverageRows, List.map_map, Function.comp_def]

private def exampleTask : TaskSnapshot :=
  ⟨"task", 1, .open,
    ⟨"Implement request", "Deliver the result", [⟨"output", "Result"⟩], [], [],
      [⟨⟨"check", "Verify result"⟩, ["output"]⟩], [⟨"discussion", 1, ["request"], [], []⟩], []⟩⟩

theorem independent_create_has_legal_publication :
    ∃ candidate, checkedCandidate (fun text => text ≠ "") (fun _ => none) (fun _ => [])
      (.create candidate) ∧
    hasSafePublication (fun tasks => validGraph (graphOf tasks)) projectTask [] [candidate] := by
  refine ⟨exampleTask, ?_, ?_⟩
  · simp [checkedCandidate, exampleTask, validSpecification, validItems, validDiscussion, delivers]
  · apply safe_single_publication
    · simp [validGraph, graphOf]
      intro id
      intro path
      cases path <;> simp [dependencyEdge] at *
    · simp only [projectTask, List.filter_nil, List.nil_append]
      refine ⟨by simp [graphOf, exampleTask], ?_, ?_⟩
      · simp [graphOf, exampleTask]
      · intro id path
        cases path <;> simp [dependencyEdge, graphOf, exampleTask] at *

-- preflight combines scope selection, checked references, complete coverage,
-- projected graph and safe publication. This nonempty witness checks that all
-- those obligations can hold together, beyond a candidate-only witness.
theorem complete_nonempty_plan_is_reachable :
    ∃ task, checkedPlan (fun text => text ≠ "") [] (fun _ => [])
      [⟨"discussion", 1, none⟩] (fun _ => some 1) (fun _ _ => ["request"])
      (fun ref => ref.id = "discussion" ∧ ref.version = 1) (fun _ _ => True)
      [] ⟨(fun _ _ => False), (fun _ _ => none), (fun _ _ _ => .passed)⟩
      [.create task] := by
  refine ⟨exampleTask, ?_⟩
  have emptyGraph : validGraph (graphOf []) := by
    simp [validGraph, graphOf]
    intro id path
    cases path <;> simp [dependencyEdge] at *
  have singletonGraph : validGraph (graphOf [exampleTask]) := by
    refine ⟨by simp [graphOf, exampleTask], ?_, ?_⟩
    · simp [graphOf, exampleTask]
    · intro id path
      cases path <;> simp [dependencyEdge, graphOf, exampleTask] at *
  have safe := safe_single_publication (fun tasks => validGraph (graphOf tasks))
    projectTask [] exampleTask emptyGraph (by simpa [projectTask] using singletonGraph)
  simpa [checkedPlan, validScopeSelection, validPlan, expandScope, selectedTasks,
    PlanItem.write, PlanItem.id, checkedCandidate, exampleTask, validSpecification,
    validItems, validDiscussion, delivers, currentScope, covered, selectedCoverage,
    coversRequirement, projectTask] using And.intro singletonGraph safe

end AgentWorkKit.Work.Planning
