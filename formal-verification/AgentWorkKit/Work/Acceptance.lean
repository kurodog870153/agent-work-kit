module

public import AgentWorkKit.Work.Planning

@[expose] public section

namespace AgentWorkKit.Work.Acceptance

open Execution

-- work-feature/task.rs (record_task_acceptance, record_requirement_acceptance)
-- and task/validity.rs (effective_criteria, overall_blocked).
structure TaskConclusion where
  criterion : String
  taskVersion : Nat
  verdict : Verdict

inductive Scope where
  | overall
  | requirement (id : String)
  deriving DecidableEq

structure RequirementConclusion where
  scope : Scope
  discussionVersion : Nat
  verdict : Verdict

structure Records where
  byTask : String → List TaskConclusion
  byDiscussion : String → List RequirementConclusion

def recordTask (records : Records) (id : String) (new : List TaskConclusion) : Records :=
  { records with byTask := fun task =>
      if task = id then records.byTask task ++ new else records.byTask task }

def recordRequirement (records : Records) (id : String) (new : RequirementConclusion) :
    Records :=
  { records with byDiscussion := fun discussion =>
      if discussion = id then records.byDiscussion discussion ++ [new]
      else records.byDiscussion discussion }

theorem task_conclusions_preserve_requirement_history (records : Records)
    (id : String) (new : List TaskConclusion) :
    (recordTask records id new).byDiscussion = records.byDiscussion := rfl

theorem requirement_conclusion_preserves_task_history (records : Records)
    (id : String) (new : RequirementConclusion) :
    (recordRequirement records id new).byTask = records.byTask := rfl

def scopeHistory (history : List RequirementConclusion) (scope : Scope) :
    List RequirementConclusion := history.filter fun conclusion => decide (conclusion.scope = scope)

theorem other_scope_unchanged (history : List RequirementConclusion)
    (scope : Scope) (new : RequirementConclusion) (different : new.scope ≠ scope) :
    scopeHistory (history ++ [new]) scope = scopeHistory history scope := by
  simp [scopeHistory, different]

structure ScopedResult where
  verdict : Option Verdict
  needsReconfirm : Bool
  deferred : Bool

def blocksOverall (result : ScopedResult) : Prop :=
  result.verdict = some .failed ∨ result.needsReconfirm = true ∨
    (result.deferred = true ∧ result.verdict ≠ some .passed)

def overallAllowed (results : List ScopedResult) : Prop :=
  ∀ result ∈ results, ¬ blocksOverall result

theorem known_failure_blocks_overall (results : List ScopedResult) (result : ScopedResult)
    (known : result ∈ results) (failed : result.verdict = some .failed) :
    ¬ overallAllowed results :=
  fun allowed => allowed result known (.inl failed)

-- work-feature/task/validity.rs (dependency_evidence, effective_criteria).
-- Related Corrections include the shared TASK basis and the exact
-- prerequisite results used by the conclusion.
structure Evidence (Reference : Type) where
  changedBasis : Bool
  prerequisitesValid : Bool
  relevantCorrections : List Reference
  reviewedCorrections : List Reference

def affected {Reference : Type} [DecidableEq Reference] (evidence : Evidence Reference) : Bool :=
  evidence.changedBasis || !evidence.prerequisitesValid ||
    evidence.relevantCorrections.any fun correction =>
      !evidence.reviewedCorrections.contains correction

theorem prerequisite_pass_does_not_review_relevant_correction
    {Reference : Type} [DecidableEq Reference] (evidence : Evidence Reference)
    (correction : Reference) (relevant : correction ∈ evidence.relevantCorrections)
    (unreviewed : correction ∉ evidence.reviewedCorrections) :
    affected { evidence with prerequisitesValid := true } = true := by
  simpa [affected] using
    (Or.inr ⟨correction, relevant, unreviewed⟩ :
      evidence.changedBasis = true ∨
        ∃ item, item ∈ evidence.relevantCorrections ∧ item ∉ evidence.reviewedCorrections)

def canRecordTask {Reference : Type} [DecidableEq Reference] (task : TaskSnapshot)
    (currentCriteria : List String) (conclusion : TaskConclusion)
    (evidence : Evidence Reference) : Prop :=
  task.status ≠ .retired ∧ conclusion.taskVersion = task.version ∧
    conclusion.criterion ∈ currentCriteria ∧
    (conclusion.verdict = .passed → affected evidence = false)

theorem passing_task_conclusion_requires_current_evidence
    {Reference : Type} [DecidableEq Reference] (task : TaskSnapshot)
    (currentCriteria : List String) (conclusion : TaskConclusion)
    (evidence : Evidence Reference) (allowed : canRecordTask task currentCriteria conclusion evidence)
    (passed : conclusion.verdict = .passed) : affected evidence = false :=
  allowed.2.2.2 passed

theorem retired_task_conclusion_rejected {Reference : Type} [DecidableEq Reference]
    (task : TaskSnapshot) (currentCriteria : List String) (conclusion : TaskConclusion)
    (evidence : Evidence Reference) (retired : task.status = .retired) :
    ¬ canRecordTask task currentCriteria conclusion evidence :=
  fun allowed => allowed.1 retired

-- Work checks both the owner collection and exact record version under lock.
-- An absent owner allows creation; an existing owner only allows an append
-- to that same acceptance record, at the observed version.
structure OwnerRecord where
  id : String
  version : Nat

def ownerWriteAllowed (owner : Option OwnerRecord) (id : String)
    (expected : Option Nat) : Prop :=
  match owner, expected with
  | none, none => True
  | some current, some version => current.id = id ∧ current.version = version
  | _, _ => False

theorem existing_owner_rejects_other_acceptance_id (current : OwnerRecord)
    (id : String) (expected : Nat) (different : current.id ≠ id) :
    ¬ ownerWriteAllowed (some current) id (some expected) :=
  fun permitted => different permitted.1

def canRecordRequirement (knownVersion : Nat → Prop) (currentVersion : Nat)
    (requirementsAt : Nat → List String) (conclusion : RequirementConclusion)
    (correctionsReviewed : Prop) (scopedResults : List ScopedResult) : Prop :=
  0 < conclusion.discussionVersion ∧ knownVersion conclusion.discussionVersion ∧
  (match conclusion.scope with
    | .overall => True
    | .requirement id => id ∈ requirementsAt conclusion.discussionVersion) ∧
  (conclusion.verdict = .passed → correctionsReviewed) ∧
  (conclusion.scope = .overall → conclusion.verdict = .passed →
    conclusion.discussionVersion = currentVersion → overallAllowed scopedResults)

theorem latest_overall_pass_requires_resolved_scopes (knownVersion : Nat → Prop)
    (currentVersion : Nat) (requirementsAt : Nat → List String)
    (correctionsReviewed : Prop) (results : List ScopedResult)
    (allowed : canRecordRequirement knownVersion currentVersion requirementsAt
      ⟨.overall, currentVersion, .passed⟩ correctionsReviewed results) :
    overallAllowed results :=
  allowed.2.2.2.2 rfl rfl rfl

-- Owner cardinality, candidate validation and reviewed evidence are checked
-- against the same atomic observation before either layer appends.
inductive AcceptanceWrite where
  | task (owner : String) (conclusions : List TaskConclusion)
  | requirement (owner : String) (conclusion : RequirementConclusion)

def commit (history : Records) (write : AcceptanceWrite) : Records :=
  match write with
  | .task owner conclusions => recordTask history owner conclusions
  | .requirement owner conclusion => recordRequirement history owner conclusion

def currentScopedConclusion (history : List RequirementConclusion) (scope : Scope) :
    Option RequirementConclusion :=
  (scopeHistory history scope).getLast?

theorem latest_scoped_conclusion_replaces_earlier (history : List RequirementConclusion)
    (conclusion : RequirementConclusion) :
    currentScopedConclusion (history ++ [conclusion]) conclusion.scope = some conclusion := by
  simp [currentScopedConclusion, scopeHistory]

-- work-feature/task.rs (prerequisite_conditions) and task/validity.rs.
-- A checked graph and its current effective verdicts are read together.
def verifiedPrerequisites (nodes : List Planning.TaskNode)
    (current : String → Option TaskSnapshot) (id : String) : Prop :=
  Planning.validGraph nodes ∧
  ∀ prerequisite, Planning.Path (Planning.dependencyEdge nodes) id prerequisite →
    ∃ task, current prerequisite = some task ∧ currentlyAccepted task

theorem ineffective_transitive_prerequisite_blocks (nodes : List Planning.TaskNode)
    (current : String → Option TaskSnapshot) (id prerequisite : String) (task : TaskSnapshot)
    (reachable : Planning.Path (Planning.dependencyEdge nodes) id prerequisite)
    (found : current prerequisite = some task) (ineffective : ¬ currentlyAccepted task) :
    ¬ verifiedPrerequisites nodes current id := by
  intro verified
  obtain ⟨actual, read, accepted⟩ := verified.2 prerequisite reachable
  rw [found] at read
  cases read
  exact ineffective accepted

def canCompleteInGraph (nodes : List Planning.TaskNode) (current : String → Option TaskSnapshot)
    (id : String) (expected : Nat) (referencesCurrent : Prop) : Prop :=
  ∃ task, current id = some task ∧ canComplete task expected referencesCurrent [] ∧
    verifiedPrerequisites nodes current id

theorem completion_in_graph_requires_current_transitive_evidence
    (nodes : List Planning.TaskNode) (current : String → Option TaskSnapshot)
    (id prerequisite : String) (expected : Nat) (referencesCurrent : Prop)
    (canFinish : canCompleteInGraph nodes current id expected referencesCurrent)
    (reachable : Planning.Path (Planning.dependencyEdge nodes) id prerequisite) :
    ∃ task, current prerequisite = some task ∧ currentlyAccepted task := by
  obtain ⟨_, _, _, verified⟩ := canFinish
  exact verified.2 prerequisite reachable

def latestCriterion (history : List TaskConclusion) (criterion : String) : Option TaskConclusion :=
  (history.filter (fun conclusion => conclusion.criterion == criterion)).getLast?

def effectiveCriterion {Reference : Type} [DecidableEq Reference]
    (history : List TaskConclusion) (evidence : TaskConclusion → Evidence Reference)
    (criterion : String) : Effective :=
  match latestCriterion history criterion with
  | none => .missing
  | some conclusion => effective (some conclusion.verdict) (affected (evidence conclusion))

theorem unrelated_criterion_append_preserves_effective_conclusion
    {Reference : Type} [DecidableEq Reference]
    (history : List TaskConclusion) (evidence : TaskConclusion → Evidence Reference)
    (criterion : String) (new : TaskConclusion) (distinct : new.criterion ≠ criterion) :
    effectiveCriterion (history ++ [new]) evidence criterion =
      effectiveCriterion history evidence criterion := by
  simp [effectiveCriterion, latestCriterion, distinct]

-- work-feature/task.rs (check_task_refs) reads the cited historical version
-- to test its association with the reviewed Discussion and requirement.
def taskReferenceSupports (discussion : String) (scope : Scope)
    (readTask : String → Nat → Option Planning.TaskSnapshot) (id : String) (version : Nat) : Prop :=
  0 < version ∧ ∃ task, readTask id version = some task ∧ task.id = id ∧ task.version = version ∧
    ∃ ref ∈ task.spec.discussions, ref.id = discussion ∧
      match scope with
      | .overall => True
      | .requirement requirement => requirement ∈ ref.requirements

theorem unrelated_historical_task_is_rejected (discussion id : String) (scope : Scope)
    (readTask : String → Nat → Option Planning.TaskSnapshot) (version : Nat)
    (task : Planning.TaskSnapshot) (found : readTask id version = some task)
    (unrelated : ∀ ref ∈ task.spec.discussions, ref.id ≠ discussion) :
    ¬ taskReferenceSupports discussion scope readTask id version := by
  rintro ⟨_, snapshot, read, _, _, ref, included, matched, _⟩
  rw [found] at read
  cases read
  exact unrelated ref included matched

-- A version change outside the cited result set cannot invalidate this
-- prerequisite portion of a conclusion.
def citedResultsCurrent {Result : Type}
    (currentResult : String → Option Result) (cited : List (String × Result)) : Prop :=
  ∀ entry ∈ cited, currentResult entry.1 = some entry.2

theorem uncited_prerequisite_change_preserves_result_evidence {Result : Type}
    (before after : String → Option Result) (cited : List (String × Result)) (changed : String)
    (unrelated : changed ∉ cited.map Prod.fst) (unchanged : ∀ id, id ≠ changed → after id = before id)
    (valid : citedResultsCurrent before cited) : citedResultsCurrent after cited := by
  intro entry included
  have distinct : entry.1 ≠ changed := by
    intro equal
    exact unrelated (equal ▸ List.mem_map_of_mem included)
  exact (unchanged entry.1 distinct).trans (valid entry included)

def taskBatchAllowed {Reference : Type} [DecidableEq Reference] (task : TaskSnapshot)
    (criteria : List String) (conclusions : List TaskConclusion)
    (evidence : TaskConclusion → Evidence Reference) : Prop :=
  conclusions ≠ [] ∧ (conclusions.map TaskConclusion.criterion).Nodup ∧
  ∀ conclusion ∈ conclusions, canRecordTask task criteria conclusion (evidence conclusion)

def effectiveRequirement (history : List RequirementConclusion)
    (needsReview : RequirementConclusion → Bool) (scope : Scope) : Effective :=
  match currentScopedConclusion history scope with
  | none => .missing
  | some conclusion => effective (some conclusion.verdict) (needsReview conclusion)

theorem requirement_reconfirmation_preserves_stored_pass (history : List RequirementConclusion)
    (conclusion : RequirementConclusion) (needsReview : RequirementConclusion → Bool)
    (passed : conclusion.verdict = .passed) (changed : needsReview conclusion = true) :
    currentScopedConclusion (history ++ [conclusion]) conclusion.scope = some conclusion ∧
    effectiveRequirement (history ++ [conclusion]) needsReview conclusion.scope = .needsReconfirm := by
  have recorded := latest_scoped_conclusion_replaces_earlier history conclusion
  exact ⟨recorded, by simp [effectiveRequirement, recorded, effective, passed, changed]⟩

theorem four_effective_states_are_reachable :
    effective none false = .missing ∧ effective (some .failed) false = .failed ∧
    effective (some .passed) false = .passed ∧ effective (some .passed) true = .needsReconfirm :=
  ⟨rfl, rfl, rfl, rfl⟩

-- Both the owner lookup and append observe the same state under the lock.
inductive Subject where
  | task (id : String)
  | discussion (id : String)
  deriving DecidableEq

def AcceptanceWrite.subject : AcceptanceWrite → Subject
  | .task id _ => .task id
  | .requirement id _ => .discussion id

structure AcceptanceStore where
  history : Records
  owner : Subject → Option OwnerRecord

noncomputable def appendOwned (store : AcceptanceStore) (write : AcceptanceWrite)
    (id : String) (expected : Option Nat) (candidateValid dependenciesMatch : Prop) :
    AcceptanceStore := by
  classical
  exact if ownerWriteAllowed (store.owner write.subject) id expected ∧
      candidateValid ∧ dependenciesMatch then
    ⟨commit store.history write, fun subject =>
      if subject = write.subject then some ⟨id, expected.getD 0 + 1⟩ else store.owner subject⟩
  else store

theorem owner_cannot_create_a_second_acceptance (store : AcceptanceStore) (write : AcceptanceWrite)
    (existing : OwnerRecord) (id : String) (candidateValid dependenciesMatch : Prop)
    (owned : store.owner write.subject = some existing) :
    appendOwned store write id none candidateValid dependenciesMatch = store := by
  simp [appendOwned, owned, ownerWriteAllowed]

theorem append_preserves_unrelated_owner (store : AcceptanceStore) (write : AcceptanceWrite)
    (id : String) (expected : Option Nat) (candidateValid dependenciesMatch : Prop)
    (subject : Subject) (unrelated : subject ≠ write.subject) :
    (appendOwned store write id expected candidateValid dependenciesMatch).owner subject =
      store.owner subject := by
  simp only [appendOwned]
  split
  · simp [unrelated]
  · rfl

theorem stale_evidence_preserves_both_acceptance_histories (store : AcceptanceStore)
    (write : AcceptanceWrite) (id : String) (expected : Option Nat)
    (candidateValid dependenciesMatch : Prop) (stale : ¬ dependenciesMatch) :
    appendOwned store write id expected candidateValid dependenciesMatch = store := by
  simp [appendOwned, stale]

noncomputable def recordCheckedTask {Reference : Type} [DecidableEq Reference]
    (store : AcceptanceStore) (taskId acceptanceId : String)
    (expected : Option Nat) (task : TaskSnapshot) (criteria : List String)
    (conclusions : List TaskConclusion) (evidence : TaskConclusion → Evidence Reference)
    (reviewUnchanged : Prop) : AcceptanceStore :=
  appendOwned store (.task taskId conclusions) acceptanceId expected
    (taskBatchAllowed task criteria conclusions evidence) reviewUnchanged

noncomputable def recordCheckedRequirement (store : AcceptanceStore) (discussion acceptanceId : String)
    (expected : Option Nat) (knownVersion : Nat → Prop) (currentVersion : Nat)
    (requirementsAt : Nat → List String) (conclusion : RequirementConclusion)
    (correctionsReviewed : Prop) (results : List ScopedResult)
    (taskEvidenceValid reviewUnchanged : Prop) : AcceptanceStore :=
  appendOwned store (.requirement discussion conclusion) acceptanceId expected
    (canRecordRequirement knownVersion currentVersion requirementsAt conclusion
      correctionsReviewed results ∧ taskEvidenceValid) reviewUnchanged

theorem checked_task_write_preserves_requirement_history {Reference : Type} [DecidableEq Reference]
    (store : AcceptanceStore) (taskId acceptanceId : String) (expected : Option Nat)
    (task : TaskSnapshot) (criteria : List String) (conclusions : List TaskConclusion)
    (evidence : TaskConclusion → Evidence Reference) (reviewUnchanged : Prop) :
    (recordCheckedTask store taskId acceptanceId expected task criteria conclusions
      evidence reviewUnchanged).history.byDiscussion = store.history.byDiscussion := by
  simp only [recordCheckedTask, appendOwned]
  split <;> rfl

theorem checked_requirement_write_preserves_task_history (store : AcceptanceStore)
    (discussion acceptanceId : String) (expected : Option Nat) (knownVersion : Nat → Prop)
    (currentVersion : Nat) (requirementsAt : Nat → List String)
    (conclusion : RequirementConclusion) (correctionsReviewed : Prop) (results : List ScopedResult)
    (taskEvidenceValid reviewUnchanged : Prop) :
    (recordCheckedRequirement store discussion acceptanceId expected knownVersion currentVersion
      requirementsAt conclusion correctionsReviewed results taskEvidenceValid
      reviewUnchanged).history.byTask = store.history.byTask := by
  simp only [recordCheckedRequirement, appendOwned]
  split <;> rfl

-- Concrete nonempty witnesses for record_task_acceptance and
-- record_requirement_acceptance. The checked reader supplies the version,
-- owner lookup and truthful external evidence; these witnesses do not assert
-- that a real Host has performed or approved any operation.
theorem passing_task_acceptance_is_reachable :
    let store : AcceptanceStore := ⟨⟨fun _ => [], fun _ => []⟩, fun _ => none⟩
    let conclusion : TaskConclusion := ⟨"criterion", 1, .passed⟩
    let next := recordCheckedTask store "task" "acceptance" none
      ⟨.open, 1, [.missing]⟩ ["criterion"] [conclusion]
      (fun _ => (⟨false, true, [], []⟩ : Evidence String)) True
    next.owner (.task "task") = some ⟨"acceptance", 1⟩ ∧
      next.history.byTask "task" = [conclusion] ∧
      next.history.byDiscussion "discussion" = [] := by
  simp [recordCheckedTask, appendOwned, ownerWriteAllowed, taskBatchAllowed,
    canRecordTask, affected, commit, recordTask, AcceptanceWrite.subject]

theorem historical_requirement_acceptance_is_reachable :
    let store : AcceptanceStore := ⟨⟨fun _ => [], fun _ => []⟩, fun _ => none⟩
    let conclusion : RequirementConclusion := ⟨.requirement "requirement", 1, .passed⟩
    let next := recordCheckedRequirement store "discussion" "acceptance" none
      (fun version => version = 1 ∨ version = 2) 2 (fun _ => ["requirement"])
      conclusion True [] True True
    next.owner (.discussion "discussion") = some ⟨"acceptance", 1⟩ ∧
      next.history.byDiscussion "discussion" = [conclusion] ∧
      next.history.byTask "task" = [] := by
  simp [recordCheckedRequirement, appendOwned, ownerWriteAllowed,
    canRecordRequirement, commit, recordRequirement, AcceptanceWrite.subject]

theorem accepted_task_with_prerequisite_can_complete :
    complete ⟨.open, 2, [.passed]⟩ 2 True [⟨.completed, 3, [.passed]⟩] =
      some ⟨.completed, 3, [.passed]⟩ := by
  simp [complete, canComplete, prerequisitesAccepted, currentlyAccepted]

end AgentWorkKit.Work.Acceptance
