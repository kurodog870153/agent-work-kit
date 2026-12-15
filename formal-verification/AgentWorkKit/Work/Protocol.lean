module

public import AgentWorkKit.Work.Acceptance
public import AgentWorkKit.Work.Apply
public import AgentWorkKit.Work.Discussion
public import AgentWorkKit.Work.Correction
public import AgentWorkKit.Skill.Protocol
public import Mathlib.Data.Finset.Card
public import Mathlib.Data.Nat.Find

@[expose] public section
namespace AgentWorkKit.Work.Protocol

-- Sources: skills/work/instructions/instructions.md;
-- skills/work/instructions/task/instructions.md;
-- skills/work/instructions/execute/instructions.md;
-- skills/shared/bootstrap.md, CLI contracts;
-- instructions/global-instructions.md clarification/authorization/verification;
-- host_simulation/scenarios/{discussion,planning,task,capability}.py.
-- Milestones certify CURRENT reviewed prerequisites, not a persistent workflow
-- or an operation log. A caller selects a dependency-closed purpose; unrelated
-- operations have no imposed order. Existing valid evidence can supply initial
-- certificates. Historical records are handled separately by Records / Apply.
-- The Work Root's Project Root Runtime section governs the actual directory
-- supplied by the Host. Directory resolution and physical storage are checked
-- by the CLI and Host Simulation outside the milestone model.
inductive Milestone where
  | facts | requirements | discussion | specification | saved | reviewed | approved
  | published | authorized | executed | verified | taskAccepted | completed
  | requirementAccepted | corrected | repaired
  deriving DecidableEq, Repr

def rank : Milestone → Nat
  | .facts | .authorized | .requirementAccepted | .taskAccepted | .corrected => 0
  | .requirements | .repaired => 1
  | .discussion => 2 | .specification => 3 | .saved => 4 | .reviewed => 5
  | .approved => 6 | .published => 7 | .executed => 8 | .verified => 9 | .completed => 10

def prerequisites : Milestone → List Milestone
  | .facts | .authorized | .taskAccepted | .requirementAccepted | .corrected => []
  | .requirements => [.facts]
  | .discussion => [.requirements]
  | .specification => [.discussion]
  | .saved => [.specification]
  | .reviewed => [.saved]
  | .approved => [.reviewed]
  | .published => [.approved]
  | .executed => [.published, .authorized]
  | .verified => [.executed]
  | .completed => [.published, .taskAccepted]
  | .repaired => [.authorized]

-- Host inputs established externally by the request, formal queries and source validation.
def executeEntryReady (requested target approved authorized validSources declined : Bool) : Prop :=
  requested = true ∧ target = true ∧ approved = true ∧ authorized = true ∧
    validSources = true ∧ declined = false

theorem explicit_approved_execution_can_enter_without_another_selection :
    executeEntryReady true true true true true false := by
  simp [executeEntryReady]

theorem execution_entry_requires_valid_sources_and_no_conflicting_decline
    (requested target approved authorized : Bool) :
    ¬ executeEntryReady requested target approved authorized false false ∧
    ¬ executeEntryReady requested target approved authorized true true := by
  simp [executeEntryReady]

-- This is a duty at a reporting/pause/end boundary, not a guard on TASK completion.
def attemptSaveDue (actualOutcome atBoundary confirmed : Bool) : Prop :=
  actualOutcome = true ∧ atBoundary = true ∧ confirmed = false

theorem meaningful_outcome_requires_save_confirmation_at_boundary (confirmed : Bool) :
    attemptSaveDue true true confirmed ↔ confirmed = false := by
  simp [attemptSaveDue]

theorem independent_acceptance_without_execution_has_no_attempt_duty (atBoundary confirmed : Bool) :
    ¬ attemptSaveDue false atBoundary confirmed := by
  simp [attemptSaveDue]

theorem prerequisite_rank_strictly_decreases (m p : Milestone)
    (dependency : p ∈ prerequisites m) : rank p < rank m := by
  cases m <;> simp_all [prerequisites, rank] <;>
    rcases dependency with rfl | rfl <;> decide

def closed (needed : Finset Milestone) : Prop :=
  ∀ m ∈ needed, ∀ p ∈ prerequisites m, p ∈ needed

def ordered (done : Finset Milestone) : Prop :=
  ∀ m ∈ done, ∀ p ∈ prerequisites m, p ∈ done

def ready (needed done : Finset Milestone) (m : Milestone) : Prop :=
  m ∈ needed ∧ m ∉ done ∧ ∀ p ∈ prerequisites m, p ∈ done

theorem ready_and_order_forbidden_are_disjoint (needed done : Finset Milestone)
    (m p : Milestone) (next : ready needed done m) (dependency : p ∈ prerequisites m) :
    p ∈ done := next.2.2 p dependency

-- No hidden internal deadlock: take the missing certificate of least rank.
-- Missing authorization, user input or tool availability is considered below,
-- separately from internal prerequisite ordering.
theorem unfinished_closed_purpose_has_an_internal_next (needed done : Finset Milestone)
    (completeScope : closed needed) (unfinished : ¬ needed ⊆ done) :
    ∃ m, ready needed done m := by
  classical
  have missing : ∃ n : Nat, ∃ m ∈ needed, m ∉ done ∧ rank m = n := by
    obtain ⟨m, hm, absent⟩ := Finset.not_subset.mp unfinished
    exact ⟨rank m, m, hm, absent, rfl⟩
  obtain ⟨m, hm, absent, minimal⟩ := Nat.find_spec missing
  refine ⟨m, hm, absent, ?_⟩
  intro p hp
  by_contra notDone
  have smaller := prerequisite_rank_strictly_decreases m p hp
  have minBound := Nat.find_min' missing
    (show ∃ q ∈ needed, q ∉ done ∧ rank q = rank p from
      ⟨p, completeScope m hm p hp, notDone, rfl⟩)
  omega

-- gate supplies operation-specific facts, not authority created by scheduling.
-- In particular use publicationPermit, Execution.canStart/canComplete and
-- Acceptance.canRecordTask below at their respective operation boundaries.
inductive Advance (needed : Finset Milestone) (gate : Milestone → Prop) :
    Finset Milestone → Finset Milestone → Prop
  | establish (done : Finset Milestone) (m : Milestone)
      (next : ready needed done m) (external : gate m) :
      Advance needed gate done (insert m done)

theorem advance_preserves_order (needed : Finset Milestone) (gate : Milestone → Prop)
    {before after : Finset Milestone} (step : Advance needed gate before after)
    (prior : ordered before) : ordered after := by
  cases step with
  | establish m next external =>
    intro q hq p hp
    rcases Finset.mem_insert.mp hq with rfl | old
    · exact Finset.mem_insert_of_mem (next.2.2 p hp)
    · exact Finset.mem_insert_of_mem (prior q old p hp)

theorem arbitrary_legal_histories_preserve_order (needed : Finset Milestone)
    (gate : Milestone → Prop) {before after : Finset Milestone}
    (steps : Relation.ReflTransGen (Advance needed gate) before after) (prior : ordered before) :
    ordered after := by
  have keeps : Relation.Preserves (Advance needed gate) ordered :=
    fun _ _ h => advance_preserves_order needed gate h
  exact (Relation.preserves_reflTransGen_iff.mpr keeps) steps prior

theorem execution_cannot_skip_publication_or_authorization (needed done : Finset Milestone)
    (next : ready needed done .executed) : .published ∈ done ∧ .authorized ∈ done := by
  exact ⟨next.2.2 _ (by simp [prerequisites]), next.2.2 _ (by simp [prerequisites])⟩

theorem publication_cannot_skip_exact_candidate_approval (needed done : Finset Milestone)
    (next : ready needed done .published) : .approved ∈ done :=
  next.2.2 _ (by simp [prerequisites])

theorem independent_requirement_acceptance_needs_no_task (done : Finset Milestone)
    (notYet : .requirementAccepted ∉ done) : ready {.requirementAccepted} done .requirementAccepted := by
  exact ⟨by simp, notYet, by simp [prerequisites]⟩

-- A grounded classification of every state. Waiting is ONLY permitted for a
-- real unsatisfied gate at an internally ready milestone; stop is ONLY for an
-- observed mandatory source/specification/safety fault. Ordinary incomplete
-- work cannot be called finished or stopped arbitrarily.
inductive Disposition (needed done : Finset Milestone) (gate : Milestone → Prop)
    (fault : Prop) : Prop where
  | finished : ¬ fault → needed ⊆ done → Disposition needed done gate fault
  | stopped : fault → Disposition needed done gate fault
  | runnable (m : Milestone) : ¬ fault → ready needed done m → gate m →
      Disposition needed done gate fault
  | waiting (m : Milestone) : ¬ fault → ready needed done m →
      (∀ q, ready needed done q → ¬ gate q) →
      Disposition needed done gate fault

theorem every_applicable_state_is_handled (needed done : Finset Milestone)
    (gate : Milestone → Prop) (fault : Prop) (scope : closed needed) :
    Disposition needed done gate fault := by
  classical
  by_cases bad : fault
  · exact .stopped bad
  by_cases complete : needed ⊆ done
  · exact .finished bad complete
  by_cases available : ∃ m, ready needed done m ∧ gate m
  · obtain ⟨m, next, permitted⟩ := available
    exact .runnable m bad next permitted
  · obtain ⟨m, next⟩ := unfinished_closed_purpose_has_an_internal_next needed done scope complete
    exact .waiting m bad next (fun q hq gq => available ⟨q, hq, gq⟩)

-- Operative duties from the actual continuation/stop/verification rules.
-- A mandatory source/specification fault requires stopping its affected work;
-- otherwise report completion only with full coverage, continue an available
-- authorized action, or wait only when NO independent ready action can run.
inductive Action where
  | reportComplete | stopAffected | run (m : Milestone) | awaitExternal (m : Milestone)
  deriving DecidableEq, Repr

def controlDuties (needed done : Finset Milestone) (gate : Milestone → Prop)
    (fault : Prop) (action : Action) : Prop :=
  (fault → action = .stopAffected) ∧
  (¬ fault → needed ⊆ done → action = .reportComplete) ∧
  (¬ fault → ¬ needed ⊆ done → (∃ m, ready needed done m ∧ gate m) →
    ∃ m, action = .run m ∧ ready needed done m ∧ gate m) ∧
  (¬ fault → ¬ needed ⊆ done → (¬ ∃ m, ready needed done m ∧ gate m) →
    ∃ m, action = .awaitExternal m ∧ ready needed done m)

def permitted (needed done : Finset Milestone) (gate : Milestone → Prop)
    (fault : Prop) : Action → Prop
  | .reportComplete => ¬ fault ∧ needed ⊆ done
  | .stopAffected => fault
  | .run m => ¬ fault ∧ ready needed done m ∧ gate m
  | .awaitExternal m => ¬ fault ∧ ready needed done m ∧
      ∀ q, ready needed done q → ¬ gate q

theorem operative_duties_have_a_permitted_choice_without_assuming_consistency
    (needed done : Finset Milestone) (gate : Milestone → Prop) (fault : Prop)
    (scope : closed needed) :
    ∃ action, controlDuties needed done gate fault action ∧ permitted needed done gate fault action := by
  classical
  have disposition := every_applicable_state_is_handled needed done gate fault scope
  cases disposition with
  | finished safe complete =>
    exact ⟨.reportComplete, by simp [controlDuties, safe, complete], safe, complete⟩
  | stopped bad =>
    exact ⟨.stopAffected, by simp [controlDuties, bad], bad⟩
  | runnable m safe next available =>
    have unfinished : ¬ needed ⊆ done := fun complete => next.2.1 (complete next.1)
    have canRun : ∃ q, ready needed done q ∧ gate q := ⟨m, next, available⟩
    refine ⟨.run m, ?_, safe, next, available⟩
    simp [controlDuties, safe, unfinished, canRun, next, available]
  | waiting m safe next unavailable =>
    have unfinished : ¬ needed ⊆ done := fun complete => next.2.1 (complete next.1)
    have cannotRun : ¬ ∃ q, ready needed done q ∧ gate q := by
      rintro ⟨q, hq, allowed⟩
      exact unavailable q hq allowed
    refine ⟨.awaitExternal m, ?_, safe, next, unavailable⟩
    simp [controlDuties, safe, unfinished, cannotRun, next]

-- Conditional finite progress assumes the actual necessary outside gates
-- become available and are scheduled. It constructs a legal completion trace;
-- it does NOT quantify over arbitrary AI behavior or unresponsive users.
theorem completion_under_available_external_gates (needed done : Finset Milestone)
    (gate : Milestone → Prop) (scope : closed needed)
    (available : ∀ m ∈ needed, gate m) :
    ∃ final, Relation.ReflTransGen (Advance needed gate) done final ∧ needed ⊆ final := by
  classical
  suffices ∀ n : Nat, ∀ current : Finset Milestone, (needed \ current).card = n →
      ∃ final, Relation.ReflTransGen (Advance needed gate) current final ∧ needed ⊆ final by
    exact this _ done rfl
  intro n
  induction n using Nat.strong_induction_on with
  | ind n ih =>
    intro current count
    by_cases complete : needed ⊆ current
    · exact ⟨current, .refl, complete⟩
    obtain ⟨m, next⟩ := unfinished_closed_purpose_has_an_internal_next needed current scope complete
    have difference : needed \ insert m current = (needed \ current).erase m := by
      ext q
      simp [and_left_comm]
    have decrease : (needed \ insert m current).card < n := by
      rw [difference, ← count]
      exact Finset.card_erase_lt_of_mem (Finset.mem_sdiff.mpr ⟨next.1, next.2.1⟩)
    obtain ⟨final, trace, covers⟩ := ih _ decrease (insert m current) rfl
    exact ⟨final, (Relation.ReflTransGen.single
      (Advance.establish current m next (available m next.1))).trans trace, covers⟩

theorem every_advancing_step_strictly_reduces_remaining_work (needed : Finset Milestone)
    (gate : Milestone → Prop) {before after : Finset Milestone}
    (step : Advance needed gate before after) :
    (needed \ after).card < (needed \ before).card := by
  classical
  cases step with
  | establish m next external =>
    have difference : needed \ insert m before = (needed \ before).erase m := by
      ext q
      simp [and_left_comm]
    rw [difference]
    exact Finset.card_erase_lt_of_mem (Finset.mem_sdiff.mpr ⟨next.1, next.2.1⟩)

-- One full formal TASK path is a nonempty example, not the compulsory route
-- for ordinary questions, direct acceptance, Correction or offline repair.
def taskFlow : Finset Milestone :=
  {.facts, .requirements, .discussion, .specification, .saved, .reviewed, .approved,
    .published, .authorized, .executed, .verified, .taskAccepted, .completed}

theorem full_task_flow_is_dependency_closed : closed taskFlow := by
  simp [closed, taskFlow, prerequisites]

theorem full_task_flow_has_a_legal_success_path_when_its_real_gates_are_available
    (gate : Milestone → Prop) (external : ∀ m ∈ taskFlow, gate m) :
    ∃ final, Relation.ReflTransGen (Advance taskFlow gate) ∅ final ∧
      taskFlow ⊆ final ∧ ordered final := by
  obtain ⟨final, trace, complete⟩ := completion_under_available_external_gates
    taskFlow ∅ gate full_task_flow_is_dependency_closed external
  exact ⟨final, trace, complete, arbitrary_legal_histories_preserve_order
    taskFlow gate trace (by simp [ordered])⟩

-- Global clarification distinguishes missing project evidence (inspect) from
-- a material USER decision. No formal record is implied by asking a question.
structure ClarificationFacts where
  factsSurveyed : Bool
  materialUserDecisionUnknown : Bool
  irreconcilableConflict : Bool
  deriving DecidableEq

inductive ClarificationAction where
  | inspectFacts | askOneQuestion | obtainConflictDecision | proceed
  deriving DecidableEq, Repr

def clarify (facts : ClarificationFacts) : ClarificationAction :=
  if !facts.factsSurveyed then .inspectFacts
  else if facts.irreconcilableConflict then .obtainConflictDecision
  else if facts.materialUserDecisionUnknown then .askOneQuestion else .proceed

theorem clear_requirements_need_no_repeated_question :
    clarify ⟨true, false, false⟩ = .proceed := rfl

theorem unknown_project_facts_are_inspected_before_questions (unknown conflict : Bool) :
    clarify ⟨false, unknown, conflict⟩ = .inspectFacts := rfl

theorem necessary_question_and_conflict_have_distinct_causes (facts : ClarificationFacts) :
    clarify facts = .askOneQuestion ↔ facts.factsSurveyed = true ∧
      facts.irreconcilableConflict = false ∧ facts.materialUserDecisionUnknown = true := by
  cases facts with
  | mk surveyed unknown conflict =>
    cases surveyed <;> cases unknown <;> cases conflict <;> decide

-- The Host's question obligation is stronger than the CLI's flexible record
-- schema: skills/work/instructions/task/instructions.md requires one numbered
-- clarification question with actual options,
-- a recommendation and a reason. Record storage cannot enforce user-facing
-- wording or prove that the attributed answer is genuine.
structure HostQuestion where
  question : Discussion.Question
  reason : String
  numbered : Bool
  count : Nat

def properQuestion (nonblank : String → Prop) (q : HostQuestion) : Prop :=
  q.count = 1 ∧ q.numbered = true ∧ Discussion.validQuestionShape nonblank q.question ∧
    q.question.options ≠ [] ∧ q.question.recommendation.isSome = true ∧ nonblank q.reason

theorem multiple_questions_violate_the_clarification_protocol (nonblank : String → Prop)
    (q : HostQuestion) (multiple : q.count ≠ 1) : ¬ properQuestion nonblank q :=
  fun valid => multiple valid.1

theorem an_actual_numbered_question_with_options_is_reachable :
    properQuestion (fun s => s ≠ "")
      ⟨⟨"question", "Choose the required format", ["pdf", "csv"], id,
        some "pdf", none⟩, "Matches the confirmed consumer", true, 1⟩ := by
  simp [properQuestion, Discussion.validQuestionShape]

-- Optional Global Instructions add safety obligations, never permissions.
-- Risk/secret classification and authorization are trusted external inputs;
-- the guard does not inspect secrets or perform destructive actions.
def globalHostAllowed (enabled scopeAuthorized highRiskDestructive touchesSecret : Bool) : Bool :=
  scopeAuthorized && (!enabled || (!highRiskDestructive && !touchesSecret))

theorem enabling_global_never_grants_missing_authority (enabled risk secret : Bool) :
    globalHostAllowed enabled false risk secret = false := rfl

theorem global_forbids_direct_high_risk_destruction_and_secret_handling (authority : Bool) :
    globalHostAllowed true authority true false = false ∧
    globalHostAllowed true authority false true = false := by simp [globalHostAllowed]

theorem global_disabled_does_not_impose_its_additional_limits (authority risk secret : Bool) :
    globalHostAllowed false authority risk secret = authority := by simp [globalHostAllowed]

def globalChangeReady (enabled authorized readonlySurvey fullScope preserveExisting : Bool) : Bool :=
  authorized && (!enabled || (readonlySurvey && fullScope && preserveExisting))

theorem global_change_needs_prior_inspection_and_complete_scope
    (authorized surveyed scope preserved : Bool)
    (ready : globalChangeReady true authorized surveyed scope preserved = true) :
    authorized = true ∧ surveyed = true ∧ scope = true ∧ preserved = true := by
  simpa [globalChangeReady, Bool.and_eq_true, and_assoc] using ready

inductive ChangeOutcome where
  | unknown | notWritten | partiallyWritten | complete
  deriving DecidableEq, Repr

inductive Verification where
  | notRun | failed | passed
  deriving DecidableEq, Repr

inductive RecoveryAction where
  | inspectBeforeRetry | correctFromEvidence | completeOrRestoreOwned | preserveAndStop | verifyAndReport
  deriving DecidableEq, Repr

-- No automatic rollback follows verification failure. Only a known partial
-- write with known ownership and authorized safe recovery can be repaired;
-- unknown ownership preserves the actual state and stops dependent work.
def afterWrite (outcome : ChangeOutcome) (_verification : Verification)
    (ownershipKnown authorizedSafeRecovery : Bool) : RecoveryAction :=
  match outcome with
  | .unknown => .inspectBeforeRetry
  | .notWritten => .correctFromEvidence
  | .partiallyWritten => if ownershipKnown && authorizedSafeRecovery then .completeOrRestoreOwned else .preserveAndStop
  | .complete => .verifyAndReport

theorem unknown_outcome_is_inspected_before_any_retry (v : Verification) (owner safe : Bool) :
    afterWrite .unknown v owner safe = .inspectBeforeRetry := rfl

theorem uncertain_ownership_or_unsafe_partial_recovery_preserves_state
    (v : Verification) (owner safe : Bool) (unknown : owner = false ∨ safe = false) :
    afterWrite .partiallyWritten v owner safe = .preserveAndStop := by
  rcases unknown with h | h <;> simp [afterWrite, h]

theorem failed_verification_does_not_automatically_revert_complete_writes (owner safe : Bool) :
    afterWrite .complete .failed owner safe = .verifyAndReport := rfl

theorem safe_owned_partial_recovery_is_a_legal_nonempty_path :
    afterWrite .partiallyWritten .notRun true true = .completeOrRestoreOwned := rfl

-- Exact approved candidate data and a genuine user approval are independent.
-- `authenticUserApproval` is a trusted external proposition, not inferred from
-- an AI-written origin field or a CLI digest match.
def publicationPermit (reviewed actual : Planning.Review Nat Nat)
    (approvedDigest actualDigest : Nat) (authenticUserApproval operationAuthorized : Prop) : Prop :=
  Planning.approved reviewed actual ∧ approvedDigest = actualDigest ∧
    authenticUserApproval ∧ operationAuthorized

theorem candidate_match_alone_grants_no_publication (reviewed actual : Planning.Review Nat Nat)
    (digest : Nat) : ¬ publicationPermit reviewed actual digest digest True False := by
  intro allowed
  exact allowed.2.2.2

theorem changed_candidate_or_digest_needs_new_approval (reviewed actual : Planning.Review Nat Nat)
    (approvedDigest actualDigest : Nat) (authentic authorized : Prop)
    (changed : reviewed.candidate ≠ actual.candidate ∨ approvedDigest ≠ actualDigest) :
    ¬ publicationPermit reviewed actual approvedDigest actualDigest authentic authorized := by
  intro allowed
  rcases changed with hc | hd
  · exact Planning.changed_candidate_rejected reviewed actual hc allowed.1
  · exact hd allowed.2.1

noncomputable def publish (reviewed actual : Planning.Review Nat Nat)
    (approvedDigest actualDigest : Nat) (authentic authorized : Prop)
    (preflight : Bool) (permit cleanup : Records.Store Nat → Bool)
    (store : Records.Store Nat) (entries : List (Apply.Entry Nat)) : Apply.ApplyResult Nat := by
  classical
  exact if publicationPermit reviewed actual approvedDigest actualDigest authentic authorized then
    Apply.apply preflight permit cleanup store entries
  else ⟨.conflict, store, true⟩

theorem unauthorized_or_unapproved_publication_keeps_state
    (reviewed actual : Planning.Review Nat Nat) (approvedDigest actualDigest : Nat)
    (authentic authorized : Prop) (preflight : Bool) (permit cleanup : Records.Store Nat → Bool)
    (store : Records.Store Nat) (entries : List (Apply.Entry Nat))
    (denied : ¬ publicationPermit reviewed actual approvedDigest actualDigest authentic authorized) :
    publish reviewed actual approvedDigest actualDigest authentic authorized preflight permit cleanup
      store entries = ⟨.conflict, store, true⟩ := by simp [publish, denied]

theorem every_publication_attempt_preserves_history
    (reviewed actual : Planning.Review Nat Nat) (approvedDigest actualDigest : Nat)
    (authentic authorized : Prop) (preflight : Bool) (permit cleanup : Records.Store Nat → Bool)
    (store : Records.Store Nat) (entries : List (Apply.Entry Nat))
    (ref : Records.Reference) (old : Nat) (found : Records.read store ref = some old) :
    Records.read (publish reviewed actual approvedDigest actualDigest authentic authorized preflight
      permit cleanup store entries).store ref = some old := by
  unfold publish
  split
  · exact Apply.apply_preserves_read preflight permit cleanup store entries ref old found
  · exact found

-- An uncertain/partial write is not permission to repeat it. Observe actual
-- persisted state first, then reuse only the exact compatible candidate;
-- an observed conflict requires review/approval again, without rollback.
inductive Knowledge where
  | unknown | observedCompatible | observedConflict
  deriving DecidableEq, Repr

def retryAllowed (knowledge : Knowledge) (exactApproval currentSources authorized : Bool) : Bool :=
  decide (knowledge = .observedCompatible) && exactApproval && currentSources && authorized

theorem unknown_or_conflicting_effects_cannot_be_retried (knowledge : Knowledge)
    (approval sources authorized : Bool)
    (uncertain : knowledge = .unknown ∨ knowledge = .observedConflict) :
    retryAllowed knowledge approval sources authorized = false := by
  rcases uncertain with rfl | rfl <;> rfl

theorem retry_requires_observation_approval_sources_and_authority (knowledge : Knowledge)
    (approval sources authorized : Bool) (safe : retryAllowed knowledge approval sources authorized = true) :
    knowledge = .observedCompatible ∧ approval = true ∧ sources = true ∧ authorized = true := by
  simpa [retryAllowed, Bool.and_eq_true, and_assoc] using safe

-- Material change removes only affected CURRENT certificates. No record is
-- removed; revoked authority or stale approval must invalidate dependents.
def reconfirm (done affected : Finset Milestone) : Finset Milestone := done \ affected

theorem reconfirm_preserves_unaffected_results (done affected : Finset Milestone)
    (m : Milestone) (old : m ∈ done) (unaffected : m ∉ affected) :
    m ∈ reconfirm done affected := Finset.mem_sdiff.mpr ⟨old, unaffected⟩

theorem changed_basis_cannot_keep_dependent_certificates (done affected : Finset Milestone)
    (prior : ordered done)
    (impact : ∀ m ∈ done, ∀ p ∈ prerequisites m, p ∈ affected → m ∈ affected) :
    ordered (reconfirm done affected) := by
  intro m hm p hp
  obtain ⟨present, unaffected⟩ := Finset.mem_sdiff.mp hm
  exact Finset.mem_sdiff.mpr ⟨prior m present p hp,
    fun bad => unaffected (impact m present p hp bad)⟩

def affectedBy (changed : Finset Milestone) (m : Milestone) : Prop :=
  ∃ source ∈ changed,
    Relation.ReflTransGen (fun p q => p ∈ prerequisites q) source m

noncomputable def revalidate (done changed : Finset Milestone) : Finset Milestone := by
  classical
  exact done.filter fun m => ¬ affectedBy changed m

theorem all_known_indirect_dependents_need_revalidation (done changed : Finset Milestone)
    (prior : ordered done) : ordered (revalidate done changed) := by
  classical
  intro m hm p hp
  obtain ⟨present, unaffected⟩ := Finset.mem_filter.mp hm
  apply Finset.mem_filter.mpr
  refine ⟨prior m present p hp, ?_⟩
  rintro ⟨source, seed, path⟩
  exact unaffected ⟨source, seed, path.trans (Relation.ReflTransGen.single hp)⟩

theorem materially_changed_certificates_are_removed (done changed : Finset Milestone)
    (m : Milestone) (seed : m ∈ changed) : m ∉ revalidate done changed := by
  classical
  intro retained
  exact (Finset.mem_filter.mp retained).2 ⟨m, seed, .refl⟩

theorem independent_authorization_survives_review_changes :
    .authorized ∈ revalidate {.reviewed, .authorized} {.reviewed} := by
  classical
  apply Finset.mem_filter.mpr
  refine ⟨by simp, ?_⟩
  rintro ⟨source, seed, path⟩
  cases path with
  | refl => simp at seed
  | tail previous edge => simp [prerequisites] at edge

-- Task technical nodes hand off only applicable material constraints to the
-- formal specification; Execute consumes that specification, not Task bodies.
-- Semantic applicability and sufficiency of wording remain source review.
def carriedConstraints (constraints : List (String × Bool)) : List String :=
  (constraints.filter fun c => c.2).map Prod.fst

theorem constraint_handoff_is_exact (constraints : List (String × Bool)) (text : String) :
    text ∈ carriedConstraints constraints ↔ ∃ c ∈ constraints, c.2 = true ∧ c.1 = text := by
  simp [carriedConstraints]

theorem clear_requirements_do_not_require_a_question :
    Discussion.confirms [⟨"request", "Do this"⟩] [] (.request "request") := by
  simp [Discussion.confirms]

theorem direct_requirement_acceptance_is_a_nonempty_legal_purpose :
    closed {.requirementAccepted} ∧ ordered (∅ : Finset Milestone) ∧
    ready {.requirementAccepted} ∅ .requirementAccepted := by
  simp [closed, ordered, ready, prerequisites]

theorem skipping_preview_review_is_an_actual_rejection :
    ¬ ready {.approved, .saved} {.saved} .approved := by
  simp [ready, prerequisites]

theorem legitimate_waiting_and_resume_are_reachable :
    Disposition {.authorized} ∅ (fun _ => False) False ∧
    Advance {.authorized} (fun _ => True) ∅ {.authorized} := by
  exact ⟨.waiting .authorized (by simp) ⟨by simp, by simp, by simp [prerequisites]⟩
    (by simp), .establish ∅ .authorized ⟨by simp, by simp, by simp [prerequisites]⟩ trivial⟩

end AgentWorkKit.Work.Protocol
