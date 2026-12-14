module

public import AgentWorkKit.Work.Protocol
public import AgentWorkKit.Work.Repair

@[expose] public section
namespace AgentWorkKit.Work.ReviewProtocol

-- Sources: skills/work/instructions/task/instructions.md, rules 9-11;
-- skills/work/instructions/instructions.md, Formal record rules;
-- skills/shared/bootstrap.md, CLI contracts;
-- .github/scripts/release/host_simulation/scenarios/{capability,planning,task}.py
-- review_exact_task_candidate, verify_interrupted_apply, reassess_material_changes.
-- The task scenario exercises distinct approval, publication and execution
-- decisions in independent_candidate_and_operation_authority.
-- Snapshot identity represents the exact canonical candidate AND reviewed
-- dependencies plus a fresh Save generation. Actual digest computation, user
-- attribution, lock/IO and semantic review remain external responsibilities.
-- PublishPoint is an OBSERVED event; it is never part of the approved content.
-- Session tracks the Save sequence of one candidate, not a global revision.
-- Root-wide durable allocation is specified by Planning.PreviewRegistry;
-- the dependency token denotes only the actual reviewed records/collections,
-- whose detailed matching contract is Planning.Dependencies.
structure Snapshot where
  generation : Nat
  content : Planning.Review (List (Apply.Candidate Nat)) Nat

structure Session where
  generation : Nat
  saved : Option Snapshot
  reviewed : Option Snapshot
  approved : Option Snapshot

def initial : Session := ⟨0, none, none, none⟩

def save (s : Session) (content : Planning.Review (List (Apply.Candidate Nat)) Nat) : Session :=
  ⟨s.generation + 1, some ⟨s.generation + 1, content⟩, none, none⟩

def review (s : Session) : Session := {s with reviewed := s.saved}

noncomputable def approve (s : Session) (genuineUserDecision : Snapshot → Prop) : Session := by
  classical
  exact match s.saved with
    | none => s
    | some snapshot =>
      if s.reviewed = some snapshot ∧ genuineUserDecision snapshot then
        {s with approved := some snapshot}
      else s

def maySubmit (s : Session) (currentDependencies : Nat)
    (genuineUserDecision : Snapshot → Prop) (authorized sourcesCurrent : Prop) : Prop :=
  ∃ snapshot, s.saved = some snapshot ∧ s.reviewed = some snapshot ∧
    s.approved = some snapshot ∧ snapshot.generation = s.generation ∧
    snapshot.content.dependencies = currentDependencies ∧
    genuineUserDecision snapshot ∧ authorized ∧ sourcesCurrent

noncomputable def submit (s : Session) (currentDependencies : Nat)
    (genuineUserDecision : Snapshot → Prop) (authorized sourcesCurrent : Prop)
    (preflight : Bool) (permit cleanup : Records.Store Nat → Bool)
    (store : Records.Store Nat) (event : Apply.Candidate Nat → Records.PublishPoint) :
    Apply.ApplyResult Nat := by
  classical
  exact match s.saved with
    | none => ⟨.conflict, store, true⟩
    | some snapshot =>
      if maySubmit s currentDependencies genuineUserDecision authorized sourcesCurrent then
        Apply.apply preflight permit cleanup store
          (snapshot.content.candidate.map fun c => ⟨c, event c⟩)
      else ⟨.conflict, store, true⟩

theorem saving_even_identical_content_requires_fresh_review_and_approval
    (s : Session) (content : Planning.Review (List (Apply.Candidate Nat)) Nat)
    (dependencies : Nat) (user : Snapshot → Prop) (authorized sources : Prop) :
    (save s content).generation = s.generation + 1 ∧
    ¬ maySubmit (save s content) dependencies user authorized sources := by
  simp [save, maySubmit]

theorem unreviewed_candidate_cannot_be_approved (s : Session)
    (user : Snapshot → Prop) (unreviewed : s.reviewed = none) : approve s user = s := by
  cases saved : s.saved <;> simp [approve, saved, unreviewed]

theorem forged_approval_fields_do_not_prove_a_user_decision (s : Session)
    (dependencies : Nat) (authorized sources : Prop) :
    ¬ maySubmit s dependencies (fun _ => False) authorized sources := by simp [maySubmit]

theorem capability_or_candidate_approval_cannot_authorize_submission (s : Session)
    (dependencies : Nat) (user : Snapshot → Prop) (sources : Prop) :
    ¬ maySubmit s dependencies user False sources := by simp [maySubmit]

theorem changed_reviewed_dependencies_require_reapproval (s : Session) (snapshot : Snapshot)
    (saved : s.saved = some snapshot) (dependencies : Nat) (user : Snapshot → Prop)
    (authorized sources : Prop) (changed : snapshot.content.dependencies ≠ dependencies) :
    ¬ maySubmit s dependencies user authorized sources := by
  simp [maySubmit, saved, changed]

-- An explicit reply can supply these two facts after review. An effective
-- authorization can also already exist when the exact candidate is approved.
theorem reviewed_candidate_uses_independent_reply_facts (s : Session)
    (content : Planning.Review (List (Apply.Candidate Nat)) Nat)
    (approved authorized : Prop) :
    let candidate := review (save s content)
    let decision := fun snapshot : Snapshot =>
      snapshot = ⟨s.generation + 1, content⟩ ∧ approved
    maySubmit (approve candidate decision) content.dependencies decision authorized True ↔
      approved ∧ authorized := by
  classical
  by_cases h : approved <;> simp [approve, review, save, maySubmit, h]

theorem rejected_submission_preserves_store_and_preview (s : Session) (dependencies : Nat)
    (user : Snapshot → Prop) (authorized sources : Prop) (preflight : Bool)
    (permit cleanup : Records.Store Nat → Bool) (store : Records.Store Nat)
    (event : Apply.Candidate Nat → Records.PublishPoint)
    (rejected : ¬ maySubmit s dependencies user authorized sources) :
    submit s dependencies user authorized sources preflight permit cleanup store event =
      ⟨.conflict, store, true⟩ := by
  cases saved : s.saved <;> simp [submit, saved, rejected]

theorem partial_or_successful_submission_keeps_all_published_history
    (s : Session) (dependencies : Nat) (user : Snapshot → Prop) (authorized sources : Prop)
    (preflight : Bool) (permit cleanup : Records.Store Nat → Bool) (store : Records.Store Nat)
    (event : Apply.Candidate Nat → Records.PublishPoint)
    (ref : Records.Reference) (old : Nat) (found : Records.read store ref = some old) :
    Records.read (submit s dependencies user authorized sources preflight permit cleanup store event).store
      ref = some old := by
  cases saved : s.saved with
  | none => simpa [submit, saved] using found
  | some snapshot =>
    simp only [submit, saved]
    split
    · exact Apply.apply_preserves_read preflight permit cleanup store _ ref old found
    · exact found

inductive PublicationStep : Records.Store Nat → Records.Store Nat → Prop
  | attempt (s : Session) (dependencies : Nat) (user : Snapshot → Prop)
      (authorized sources : Prop) (preflight : Bool) (permit cleanup : Records.Store Nat → Bool)
      (store : Records.Store Nat) (event : Apply.Candidate Nat → Records.PublishPoint) :
      PublicationStep store
        (submit s dependencies user authorized sources preflight permit cleanup store event).store

theorem arbitrary_submission_histories_preserve_fixed_versions
    (before after : Records.Store Nat) (ref : Records.Reference) (old : Nat)
    (found : Records.read before ref = some old)
    (trace : Relation.ReflTransGen PublicationStep before after) : Records.read after ref = some old := by
  have keeps : Relation.Preserves PublicationStep (fun store => Records.read store ref = some old) := by
    intro prior next step existing
    cases step
    exact partial_or_successful_submission_keeps_all_published_history
      _ _ _ _ _ _ _ _ _ _ ref old existing
  exact (Relation.preserves_reflTransGen_iff.mpr keeps) trace found

-- Executing and completing use actual current formal snapshots, references,
-- prerequisites and criterion verdicts; candidate publication is insufficient.
def executionReady (authority : Execution.Authority) (task : Execution.TaskSnapshot)
    (sources materialFactsMatch referencesCurrent : Prop)
    (prerequisites : List Execution.TaskSnapshot) : Prop :=
  sources ∧ materialFactsMatch ∧ Execution.canStart authority task referencesCurrent prerequisites

theorem stale_material_facts_stop_execution (authority : Execution.Authority)
    (task : Execution.TaskSnapshot) (sources references : Prop)
    (prerequisites : List Execution.TaskSnapshot) :
    ¬ executionReady authority task sources False references prerequisites := by simp [executionReady]

theorem approved_task_without_host_permission_cannot_execute (task : Execution.TaskSnapshot)
    (sources facts references : Prop) (prerequisites : List Execution.TaskSnapshot) :
    ¬ executionReady ⟨False, True⟩ task sources facts references prerequisites := by
  simp [executionReady, Execution.canStart]

def conclusionReady (task : Execution.TaskSnapshot) (criteria : List String)
    (conclusion : Acceptance.TaskConclusion) (evidence : Acceptance.Evidence Nat)
    (actualJudgment designatedConfirmation : Prop) : Prop :=
  Acceptance.canRecordTask task criteria conclusion evidence ∧ actualJudgment ∧ designatedConfirmation

theorem passing_requires_current_evidence_and_actual_judgment (task : Execution.TaskSnapshot)
    (criteria : List String) (conclusion : Acceptance.TaskConclusion)
    (evidence : Acceptance.Evidence Nat) (judgment confirmation : Prop)
    (ready : conclusionReady task criteria conclusion evidence judgment confirmation)
    (passed : conclusion.verdict = .passed) :
    Acceptance.affected evidence = false ∧ judgment ∧ confirmation :=
  ⟨Acceptance.passing_task_conclusion_requires_current_evidence task criteria conclusion evidence
    ready.1 passed, ready.2⟩

-- Bind the scheduling lemmas to actual domain predicates. `outside` supplies
-- reviewed facts / genuine user responses / actual tool observations; it does
-- not replace the independently checked domain conditions below. Other record
-- operations keep their existing Discussion / Correction / Repair contracts.
structure Boundary where
  session : Session
  currentDependencies : Nat
  userDecision : Snapshot → Prop
  authority : Execution.Authority
  task : Execution.TaskSnapshot
  referencesCurrent : Prop
  sourcesCurrent : Prop
  mandatoryCompatible : Prop
  materialFactsMatch : Prop
  prerequisites : List Execution.TaskSnapshot
  criterionIds : List String
  conclusion : Acceptance.TaskConclusion
  acceptanceEvidence : Acceptance.Evidence Nat
  designatedConfirmation : Prop
  store : Records.Store Nat
  preflight : Bool
  permit : Records.Store Nat → Bool
  cleanup : Records.Store Nat → Bool
  publicationEvent : Apply.Candidate Nat → Records.PublishPoint

def domainGate (b : Boundary) (outside : Protocol.Milestone → Prop)
    (m : Protocol.Milestone) : Prop := outside m ∧ b.mandatoryCompatible ∧
  match m with
  | .saved => b.session.saved.isSome = true
  | .reviewed => ∃ snapshot, b.session.saved = some snapshot ∧ b.session.reviewed = some snapshot
  | .approved => ∃ snapshot, b.session.saved = some snapshot ∧ b.session.reviewed = some snapshot ∧
      b.session.approved = some snapshot ∧ snapshot.generation = b.session.generation ∧
      b.userDecision snapshot
  | .published => maySubmit b.session b.currentDependencies b.userDecision
      b.authority.operationGranted b.sourcesCurrent ∧
      (submit b.session b.currentDependencies b.userDecision b.authority.operationGranted
        b.sourcesCurrent b.preflight b.permit b.cleanup b.store b.publicationEvent).outcome = .success
  | .authorized => b.authority.operationGranted
  | .executed => executionReady b.authority b.task b.sourcesCurrent b.materialFactsMatch
      b.referencesCurrent b.prerequisites
  | .taskAccepted => b.sourcesCurrent ∧
      conclusionReady b.task b.criterionIds b.conclusion b.acceptanceEvidence
        (outside .taskAccepted) b.designatedConfirmation
  | .completed => b.sourcesCurrent ∧
      Execution.canComplete b.task b.task.version b.referencesCurrent b.prerequisites
  | _ => True

theorem real_execution_gate_cannot_be_replaced_by_a_success_flag (b : Boundary)
    (outside : Protocol.Milestone → Prop) (allowed : domainGate b outside .executed) :
    b.authority.operationGranted ∧ b.authority.approvedTask ∧
      b.task.status = .open ∧ b.referencesCurrent ∧
      Execution.prerequisitesAccepted b.prerequisites := allowed.2.2.2.2

theorem real_completion_gate_requires_every_current_criterion (b : Boundary)
    (outside : Protocol.Milestone → Prop) (allowed : domainGate b outside .completed) :
    ∀ criterion ∈ b.task.criteria, criterion = Execution.Effective.passed := allowed.2.2.2.2.2.2.1

def boundaryFault (b : Boundary) (needed : Finset Protocol.Milestone) : Prop :=
  ¬ b.sourcesCurrent ∨ ¬ b.mandatoryCompatible ∨
    ((Protocol.Milestone.executed ∈ needed ∨ Protocol.Milestone.completed ∈ needed) ∧
      (b.task.status = .retired ∨ ¬ b.materialFactsMatch))

theorem domain_state_has_a_grounded_next_wait_or_stop (b : Boundary)
    (outside : Protocol.Milestone → Prop) (needed done : Finset Protocol.Milestone)
    (scope : Protocol.closed needed) :
    Protocol.Disposition needed done (domainGate b outside) (boundaryFault b needed) :=
  Protocol.every_applicable_state_is_handled needed done (domainGate b outside)
    (boundaryFault b needed) scope

theorem retired_task_execution_is_a_stop_not_an_authorization_wait (b : Boundary)
    (outside : Protocol.Milestone → Prop) (needed done : Finset Protocol.Milestone)
    (execution : Protocol.Milestone.executed ∈ needed) (retired : b.task.status = .retired) :
    Protocol.Disposition needed done (domainGate b outside) (boundaryFault b needed) :=
  .stopped (.inr (.inr ⟨.inl execution, .inl retired⟩))

theorem domain_gated_histories_preserve_actual_operation_order (b : Boundary)
    (outside : Protocol.Milestone → Prop) (needed before after : Finset Protocol.Milestone)
    (initialOrder : Protocol.ordered before)
    (trace : Relation.ReflTransGen (Protocol.Advance needed (domainGate b outside)) before after) :
    Protocol.ordered after := Protocol.arbitrary_legal_histories_preserve_order
      needed (domainGate b outside) trace initialOrder

theorem execution_success_is_not_task_acceptance_or_completion :
    let task : Execution.TaskSnapshot := ⟨.open, 1, [.missing]⟩
    Execution.canStart ⟨True, True⟩ task True [] ∧
      ¬ Execution.canComplete task 1 True [] := by
  simp [Execution.canStart, Execution.canComplete, Execution.prerequisitesAccepted]

-- skills/work/instructions/execute/instructions.md recommends Red/Green,
-- but only imposes these evidence
-- conditions WHEN that method is used. A compiler/setup failure is not Red;
-- a successful exit with no reached behavior is not Green.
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

-- Repair isolation and original backups are Host obligations. Seal checks a
-- local record, not cross-record truth or permission to replace original data.
def replacementReady (explicitAuthorization originalBackup isolatedWriters verifiedMeaning
    verifiedPinnedHistory verifiedCrossRecordConsistency : Prop) : Prop :=
  explicitAuthorization ∧ originalBackup ∧ isolatedWriters ∧ verifiedMeaning ∧
    verifiedPinnedHistory ∧ verifiedCrossRecordConsistency

theorem local_seal_cannot_authorize_replacing_originals (backup isolation meaning history consistent : Prop) :
    ¬ replacementReady False backup isolation meaning history consistent := by simp [replacementReady]

def exampleContent : Planning.Review (List (Apply.Candidate Nat)) Nat :=
  ⟨"reviewed-preview", [⟨⟨.task, "deliverable"⟩, 0, 7⟩,
    ⟨⟨.task, "following"⟩, 0, 9⟩], 4⟩

noncomputable def exampleApproved : Session :=
  approve (review (save initial exampleContent)) (fun _ => True)

theorem complete_save_review_approval_publication_is_reachable :
    maySubmit exampleApproved 4 (fun _ => True) True True ∧
    (submit exampleApproved 4 (fun _ => True) True True true (fun _ => true) (fun _ => true)
      (fun _ => []) (fun _ => .confirmed)).outcome = .success ∧
    Records.read (submit exampleApproved 4 (fun _ => True) True True true
      (fun _ => true) (fun _ => true) (fun _ => []) (fun _ => .confirmed)).store
      ⟨⟨.task, "deliverable"⟩, 1⟩ = some 7 := by
  simp [exampleApproved, approve, review, save, initial, exampleContent, maySubmit,
    submit, Apply.apply, Apply.publishAll, Apply.publish, Apply.classify,
    Apply.Candidate.reference, Records.write, Records.latest, Records.append, Records.read]

theorem publication_after_interruption_is_not_confirmed_success :
    (submit exampleApproved 4 (fun _ => True) True True true (fun _ => true) (fun _ => true)
      (fun _ => []) (fun _ => .afterPublication)).outcome = .unconfirmed ∧
    (submit exampleApproved 4 (fun _ => True) True True true (fun _ => true) (fun _ => true)
      (fun _ => []) (fun _ => .afterPublication)).previewRetained = true := by
  simp [exampleApproved, approve, review, save, initial, exampleContent, maySubmit,
    submit, Apply.apply, Apply.publishAll, Apply.publish, Apply.classify,
    Apply.Candidate.reference, Records.write, Records.latest]

theorem inspected_partial_publication_can_resume_the_same_approved_candidate :
    let first := submit exampleApproved 4 (fun _ => True) True True true
      (fun _ => true) (fun _ => true) (fun _ => []) (fun _ => .afterPublication)
    let resumed := submit exampleApproved 4 (fun _ => True) True True true
      (fun _ => true) (fun _ => true) first.store (fun _ => .confirmed)
    first.outcome = .unconfirmed ∧ first.previewRetained = true ∧
      Records.read first.store ⟨⟨.task, "deliverable"⟩, 1⟩ = some 7 ∧
      Records.read first.store ⟨⟨.task, "following"⟩, 1⟩ = none ∧
      Protocol.retryAllowed .observedCompatible true true true = true ∧
      resumed.outcome = .success ∧ resumed.previewRetained = false ∧
      Records.latest resumed.store ⟨.task, "deliverable"⟩ = 1 ∧
      Records.read resumed.store ⟨⟨.task, "following"⟩, 1⟩ = some 9 := by
  simp [exampleApproved, approve, review, save, initial, exampleContent, maySubmit,
    submit, Apply.apply, Apply.publishAll, Apply.publish, Apply.classify,
    Apply.Candidate.reference, Records.write, Records.latest, Records.read, Records.append,
    Protocol.retryAllowed]

-- A single synthetic boundary satisfies the actual domain predicates together,
-- not only an arbitrary scheduling gate. True external facts below represent
-- assumed genuine user decisions and observations, never real-world evidence.
noncomputable def exampleBoundary : Boundary :=
  ⟨exampleApproved, 4, fun _ => True, ⟨True, True⟩,
    ⟨.open, 1, [.passed]⟩, True, True, True, True, [], ["criterion"],
    ⟨"criterion", 1, .passed⟩, ⟨false, true, [], []⟩, True,
    fun _ => [], true, fun _ => true, fun _ => true, fun _ => .confirmed⟩

theorem complete_domain_gated_task_history_is_reachable :
    ¬ boundaryFault exampleBoundary Protocol.taskFlow ∧
    ∃ final, Relation.ReflTransGen
      (Protocol.Advance Protocol.taskFlow (domainGate exampleBoundary (fun _ => True)))
      ∅ final ∧ Protocol.taskFlow ⊆ final ∧ Protocol.ordered final := by
  have available : ∀ m ∈ Protocol.taskFlow, domainGate exampleBoundary (fun _ => True) m := by
    intro m _
    cases m <;>
      simp [domainGate, exampleBoundary, exampleApproved, approve, review, save, initial,
        exampleContent, maySubmit, submit, Apply.apply, Apply.publishAll, Apply.publish,
        Apply.classify, Apply.Candidate.reference, Records.write, Records.latest,
        Records.append, executionReady, Execution.canStart, Execution.prerequisitesAccepted,
        conclusionReady, Acceptance.canRecordTask, Acceptance.affected, Execution.canComplete]
  exact ⟨by simp [boundaryFault, exampleBoundary],
    Protocol.full_task_flow_has_a_legal_success_path_when_its_real_gates_are_available
      _ available⟩

end AgentWorkKit.Work.ReviewProtocol
