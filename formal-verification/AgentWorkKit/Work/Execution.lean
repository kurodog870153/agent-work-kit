module

public import Init

@[expose] public section

namespace AgentWorkKit.Work.Execution

-- work-feature/task.rs (prerequisite_conditions,
-- complete_task, record_execution) and task/derived.rs.
inductive TaskStatus where
  | open | completed | retired
  deriving DecidableEq

inductive Verdict where
  | failed | passed

inductive Effective where
  | missing | failed | passed | needsReconfirm
  deriving DecidableEq

def effective (verdict : Option Verdict) (affected : Bool) : Effective :=
  match verdict with
  | none => .missing
  | some .failed => if affected then .needsReconfirm else .failed
  | some .passed => if affected then .needsReconfirm else .passed

structure TaskSnapshot where
  status : TaskStatus
  version : Nat
  criteria : List Effective

def currentlyAccepted (task : TaskSnapshot) : Prop :=
  task.status = .completed ∧ ∀ criterion ∈ task.criteria, criterion = Effective.passed

def prerequisitesAccepted (prerequisites : List TaskSnapshot) : Prop :=
  ∀ task ∈ prerequisites, currentlyAccepted task

def canComplete (task : TaskSnapshot) (expected : Nat) (referencesCurrent : Prop)
    (prerequisites : List TaskSnapshot) : Prop :=
  task.status = .open ∧ task.version = expected ∧ referencesCurrent ∧
    (∀ criterion ∈ task.criteria, criterion = Effective.passed) ∧
    prerequisitesAccepted prerequisites

-- Host grants authority before execution. A subsequent attempt records an
-- observed outcome against the actual version; it does not grant authority.
structure Authority where
  operationGranted : Prop
  approvedTask : Prop

-- Shared Bootstrap and Work Execute separate selecting a capability,
-- approving an exact candidate, and authorizing a Host operation.
structure HostDecision where
  workSelected : Bool
  authority : Authority

def withSelectedWork {State : Type} (decision : HostDecision)
    (record : State → State) (state : State) : State :=
  if decision.workSelected then record state else state

theorem declining_work_keeps_formal_state {State : Type} (decision : HostDecision)
    (record : State → State) (state : State) (declined : decision.workSelected = false) :
    withSelectedWork decision record state = state := by
  simp [withSelectedWork, declined]

def canStart (authority : Authority) (task : TaskSnapshot) (referencesCurrent : Prop)
    (prerequisites : List TaskSnapshot) : Prop :=
  authority.operationGranted ∧ authority.approvedTask ∧ task.status = .open ∧
    referencesCurrent ∧ prerequisitesAccepted prerequisites

def canRecord (executed current : TaskSnapshot) (referencesCurrent : Prop)
    (prerequisites : List TaskSnapshot) : Prop :=
  executed.status = .open ∧
    (executed.version = current.version → referencesCurrent ∧ prerequisitesAccepted prerequisites)

theorem completion_requires_effective_prerequisite (task dependency : TaskSnapshot)
    (expected : Nat) (referencesCurrent : Prop) (prerequisites : List TaskSnapshot)
    (allowed : canComplete task expected referencesCurrent prerequisites)
    (included : dependency ∈ prerequisites) :
    currentlyAccepted dependency :=
  allowed.2.2.2.2 dependency included

theorem needs_reconfirmation_blocks_completion (task : TaskSnapshot) (expected : Nat)
    (referencesCurrent : Prop) (prerequisites : List TaskSnapshot)
    (needsReview : Effective.needsReconfirm ∈ task.criteria) :
    ¬ canComplete task expected referencesCurrent prerequisites := by
  intro allowed
  have passed := allowed.2.2.2.1 _ needsReview
  cases passed

theorem historical_open_version_can_be_recorded (executed current : TaskSnapshot)
    (referencesCurrent : Prop) (prerequisites : List TaskSnapshot)
    (wasOpen : executed.status = .open) (historical : executed.version < current.version) :
    canRecord executed current referencesCurrent prerequisites :=
  ⟨wasOpen, fun same => False.elim (Nat.ne_of_lt historical same)⟩

theorem recording_current_requires_revalidation (task : TaskSnapshot) (referencesCurrent : Prop)
    (prerequisites : List TaskSnapshot) (recordable : canRecord task task referencesCurrent
      prerequisites) : referencesCurrent ∧ prerequisitesAccepted prerequisites :=
  recordable.2 rfl

theorem starting_requires_host_authority (authority : Authority) (task : TaskSnapshot)
    (referencesCurrent : Prop) (prerequisites : List TaskSnapshot)
    (start : canStart authority task referencesCurrent prerequisites) :
    authority.operationGranted :=
  start.1

theorem approved_task_does_not_authorize_operation (task : TaskSnapshot)
    (referencesCurrent : Prop) (prerequisites : List TaskSnapshot) :
    ¬ canStart ⟨False, True⟩ task referencesCurrent prerequisites :=
  fun allowed => allowed.1

inductive AttemptResult where
  | succeeded | failed | interrupted

structure Attempt where
  id : String
  taskVersion : Nat
  result : AttemptResult

structure History where
  taskId : String
  attempts : List Attempt

def addAttempt (history : History) (taskId : String) (expected : Nat) (attempt : Attempt) :
    Option History :=
  if taskId = history.taskId ∧ expected = history.attempts.length ∧
      attempt.id ∉ history.attempts.map Attempt.id then
    some { history with attempts := history.attempts ++ [attempt] }
  else none

theorem attempt_preserves_history (history next : History) (taskId : String)
    (expected : Nat) (attempt : Attempt)
    (added : addAttempt history taskId expected attempt = some next) :
    next.taskId = history.taskId ∧ next.attempts = history.attempts ++ [attempt] ∧
      next.attempts.length = expected + 1 := by
  unfold addAttempt at added
  split at added
  · rename_i admissible
    cases added
    exact ⟨rfl, rfl, by simp [admissible.2.1]⟩
  · simp at added

theorem duplicate_attempt_rejected (history : History) (taskId : String)
    (expected : Nat) (attempt : Attempt) (duplicate : attempt.id ∈ history.attempts.map Attempt.id) :
    addAttempt history taskId expected attempt = none := by
  simp [addAttempt, duplicate]

def accumulateAttempts (history : History) (entries : List (String × Nat × Attempt)) :
    Option History :=
  entries.foldlM (fun current (taskId, expected, attempt) =>
    addAttempt current taskId expected attempt) history

theorem attempt_sequence_keeps_initial_attempts (history final : History)
    (entries : List (String × Nat × Attempt))
    (recorded : accumulateAttempts history entries = some final) :
    ∃ added, final.attempts = history.attempts ++ added := by
  induction entries generalizing history with
  | nil =>
    change some history = some final at recorded
    cases recorded
    exact ⟨[], by simp⟩
  | cons entry rest ih =>
    rcases entry with ⟨taskId, expected, attempt⟩
    cases added : addAttempt history taskId expected attempt with
    | none => simp [accumulateAttempts, List.foldlM, bind, Option.bind, added] at recorded
    | some next =>
      have continued : accumulateAttempts next rest = some final := by
        simpa [accumulateAttempts, List.foldlM, bind, Option.bind, added] using recorded
      obtain ⟨tail, appended⟩ := ih next continued
      obtain ⟨_, first, _⟩ := attempt_preserves_history history next taskId expected attempt added
      exact ⟨[attempt] ++ tail, by rw [appended, first, List.append_assoc]⟩

-- work-feature/task/validity.rs (changes_since, task_basis_details).
-- Each list contains the targets actually changed in one version transition.
def directBasisChanged {Target : Type} (pinnedTargets : List Target)
    (changesSinceReview : List (List Target)) : Prop :=
  ∃ changes ∈ changesSinceReview, ∃ target ∈ changes, target ∈ pinnedTargets

theorem reversing_a_direct_change_does_not_erase_it {Target : Type} (target : Target)
    (pinnedTargets : List Target) (pinned : target ∈ pinnedTargets) :
    directBasisChanged pinnedTargets [[target], [target]] :=
  ⟨[target], by simp, target, by simp, pinned⟩

theorem execution_does_not_depend_on_own_criterion_status (authority : Authority)
    (task : TaskSnapshot) (referencesCurrent : Prop) (prerequisites : List TaskSnapshot)
    (updatedCriteria : List Effective) :
    canStart authority { task with criteria := updatedCriteria } referencesCurrent prerequisites ↔
    canStart authority task referencesCurrent prerequisites := Iff.rfl

-- complete_task publishes the next version using the current evidence.
noncomputable def complete (task : TaskSnapshot) (expected : Nat) (referencesCurrent : Prop)
    (prerequisites : List TaskSnapshot) : Option TaskSnapshot := by
  classical
  exact if canComplete task expected referencesCurrent prerequisites then
    some { task with status := .completed, version := task.version + 1 }
  else none

theorem accepted_completion_advances_version (task next : TaskSnapshot) (expected : Nat)
    (referencesCurrent : Prop) (prerequisites : List TaskSnapshot)
    (completed : complete task expected referencesCurrent prerequisites = some next) :
    next.status = .completed ∧ next.version = expected + 1 ∧ next.criteria = task.criteria := by
  simp only [complete] at completed
  split at completed
  · rename_i allowed
    cases completed
    simp [allowed.2.1]
  · simp at completed

-- record_execution reads the precise version named by the actual attempt.
noncomputable def recordObservedAttempt (history : History)
    (readVersion : String → Nat → Option TaskSnapshot)
    (taskId : String) (current : TaskSnapshot) (expected : Nat) (attempt : Attempt)
    (referencesCurrent : Prop) (prerequisites : List TaskSnapshot) : Option History := by
  classical
  exact match readVersion taskId attempt.taskVersion with
  | none => none
  | some executed =>
    if 0 < attempt.taskVersion ∧ executed.version = attempt.taskVersion ∧
        executed.version ≤ current.version ∧ canRecord executed current referencesCurrent prerequisites
    then addAttempt history taskId expected attempt else none

theorem nonexistent_attempt_version_is_rejected (history : History)
    (readVersion : String → Nat → Option TaskSnapshot)
    (taskId : String) (current : TaskSnapshot) (expected : Nat) (attempt : Attempt)
    (referencesCurrent : Prop) (prerequisites : List TaskSnapshot)
    (missing : readVersion taskId attempt.taskVersion = none) :
    recordObservedAttempt history readVersion taskId current expected attempt referencesCurrent
      prerequisites = none := by
  simp [recordObservedAttempt, missing]

-- Source: skills/work/instructions/technical/domain/software-development/instructions.md, rules 12–13.
-- Red/Green is recommended. When adopted, Red reaches the target gap and
-- Green reaches the intended behavior with a passing result.
inductive TestResult where
  | passed | targetGap | compilationFailure | setupFailure | skipped | unknown
  deriving DecidableEq, Repr

structure TestObservation where
  behaviorReached : Bool
  result : TestResult
  deriving DecidableEq, Repr

def redGreenEvidence (red green : TestObservation) : Bool :=
  red.behaviorReached && decide (red.result = .targetGap) &&
    green.behaviorReached && decide (green.result = .passed)

theorem unrelated_failure_is_not_red (green : TestObservation) :
    redGreenEvidence ⟨false, .compilationFailure⟩ green = false ∧
    redGreenEvidence ⟨false, .setupFailure⟩ green = false := ⟨rfl, rfl⟩

theorem success_without_reached_behavior_is_not_green (red : TestObservation) :
    redGreenEvidence red ⟨false, .passed⟩ = false := by simp [redGreenEvidence]

theorem actual_gap_and_verified_fix_are_nonempty_evidence :
    redGreenEvidence ⟨true, .targetGap⟩ ⟨true, .passed⟩ = true := rfl

end AgentWorkKit.Work.Execution
