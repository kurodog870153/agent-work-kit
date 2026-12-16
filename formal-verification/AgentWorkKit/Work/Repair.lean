module

public import AgentWorkKit.Work.Records
public import AgentWorkKit.Work.Discussion
public import AgentWorkKit.Work.Planning

@[expose] public section

namespace AgentWorkKit.Work.Repair

-- work-operations/repair.rs (check_snapshot, snapshot_rules).
-- Payload-dependent checks are composed with the published version rules.
def validVersionShape (kind : Records.Kind) (version entries : Nat) : Prop :=
  0 < version ∧
    match kind with
    | .correction => version = 1
    | .execution | .requirementAcceptance => entries = version
    | .taskAcceptance => version ≤ entries
    | .discussion | .task => True

theorem correction_has_one_version (version entries : Nat)
    (valid : validVersionShape .correction version entries) : version = 1 :=
  valid.2

theorem execution_has_one_attempt_per_version (version attempts : Nat)
    (valid : validVersionShape .execution version attempts) : attempts = version :=
  valid.2

theorem task_acceptance_requires_at_least_one_conclusion_per_version (version conclusions : Nat)
    (valid : validVersionShape .taskAcceptance version conclusions) : version ≤ conclusions :=
  valid.2

structure DiscussionShape where
  version : Nat
  status : Discussion.Status
  requests : List String
  openRequests : List String
  currentStateIsDefault : Bool
  hasQuestions : Bool
  hasPending : Bool
  hasRoundEvidence : Bool

def validInitialDiscussion (snapshot : DiscussionShape) : Prop :=
  snapshot.version = 1 →
    snapshot.status = .open ∧ snapshot.currentStateIsDefault = true ∧
    snapshot.hasQuestions = false ∧ snapshot.hasPending = false ∧
    snapshot.hasRoundEvidence = false ∧ snapshot.openRequests = snapshot.requests

theorem initial_discussion_preserves_open_request_order (snapshot : DiscussionShape)
    (first : snapshot.version = 1) (valid : validInitialDiscussion snapshot) :
    snapshot.openRequests = snapshot.requests :=
  (valid first).2.2.2.2.2

def validTaskLifecycle (version : Nat) (status : Execution.TaskStatus)
    (hasRevision hasRetirement : Bool) : Prop :=
  (status = .retired ↔ hasRetirement = true) ∧
  (status ≠ .open → hasRevision = false) ∧
  (version = 1 → status = .open ∧ hasRevision = false)

theorem first_task_cannot_be_retired (revision retirement : Bool) :
    ¬ validTaskLifecycle 1 .retired revision retirement := by
  intro valid
  cases (valid.2.2 rfl).1

theorem requirement_acceptance_has_one_conclusion_per_version (version conclusions : Nat)
    (valid : validVersionShape .requirementAcceptance version conclusions) :
    conclusions = version :=
  valid.2

def validQuestionHistory (nonblank : String → Prop) (requests : List String)
    (questions : List Discussion.Question) : Prop :=
  (questions.map Discussion.Question.id).Nodup ∧
  (∀ question ∈ questions, Discussion.validQuestionShape nonblank question ∧
    ∀ answer, question.answer = some answer → answer.Valid nonblank question.options requests) ∧
  ∀ earlier question later, questions = earlier ++ question :: later →
    question.answer = none → later = []

theorem unanswered_question_must_be_last (nonblank : String → Prop) (requests : List String)
    (earlier later : List Discussion.Question) (question : Discussion.Question)
    (history : validQuestionHistory nonblank requests (earlier ++ question :: later))
    (unanswered : question.answer = none) : later = [] :=
  history.2.2 earlier question later rfl unanswered

def validAffectedCriteria (criteria affected : List String) : Prop :=
  affected.Nodup ∧ ∀ id ∈ affected, id ∈ criteria

theorem unknown_affected_criterion_is_invalid (criteria affected : List String) (id : String)
    (selected : id ∈ affected) (unknown : id ∉ criteria) :
    ¬ validAffectedCriteria criteria affected :=
  fun valid => unknown (valid.2 id selected)

def validAttempts {Attempt : Type} (version : Nat) (idOf : Attempt → String)
    (validAttempt : Attempt → Prop) (attempts : List Attempt) : Prop :=
  validVersionShape .execution version attempts.length ∧
  (attempts.map idOf).Nodup ∧ ∀ attempt ∈ attempts, validAttempt attempt

theorem repeated_attempt_is_invalid {Attempt : Type} (version : Nat) (idOf : Attempt → String)
    (validAttempt : Attempt → Prop) (attempts : List Attempt)
    (repeated : ¬ (attempts.map idOf).Nodup) :
    ¬ validAttempts version idOf validAttempt attempts :=
  fun valid => repeated valid.2.1

-- work-operations/task.rs (check_record_refs, check_task_conclusion_batch,
-- check_task_conclusion_order, check_requirement_conclusion).
def validReferenceList (kind : Records.Kind) (uniqueVersion : Bool)
    (references : List Records.Reference) : Prop :=
  (references.map fun ref => (ref.key.id, if uniqueVersion then ref.version else 0)).Nodup ∧
  ∀ ref ∈ references, ref.key.kind = kind ∧ 0 < ref.version ∧
    (kind = .correction → ref.version = 1)

structure TaskConclusionShape where
  criterion : String
  evidence : String
  taskVersion : Nat
  corrections : List Records.Reference
  prerequisites : List Records.Reference

def validTaskConclusion (nonblank : String → Prop) (taskId : String)
    (conclusion : TaskConclusionShape) : Prop :=
  nonblank conclusion.criterion ∧ nonblank conclusion.evidence ∧ 0 < conclusion.taskVersion ∧
  validReferenceList .correction false conclusion.corrections ∧
  validReferenceList .task false conclusion.prerequisites ∧
  ∀ ref ∈ conclusion.prerequisites, ref.key.id ≠ taskId

def validTaskAcceptance (nonblank : String → Prop) (taskId : String)
    (version : Nat) (conclusions : List TaskConclusionShape) : Prop :=
  validVersionShape .taskAcceptance version conclusions.length ∧
  (∀ conclusion ∈ conclusions, validTaskConclusion nonblank taskId conclusion) ∧
  conclusions.Pairwise (fun earlier later => earlier.taskVersion ≤ later.taskVersion) ∧
  (version = 1 → (conclusions.map TaskConclusionShape.criterion).Nodup ∧
    ∀ earlier ∈ conclusions, ∀ later ∈ conclusions, earlier.taskVersion = later.taskVersion)

structure RequirementConclusionShape where
  requirement : Option String
  evidence : String
  discussionVersion : Nat
  tasks : List Records.Reference
  corrections : List Records.Reference

def validRequirementAcceptance (nonblank : String → Prop) (version : Nat)
    (conclusions : List RequirementConclusionShape) : Prop :=
  validVersionShape .requirementAcceptance version conclusions.length ∧
  ∀ conclusion ∈ conclusions, nonblank conclusion.evidence ∧ 0 < conclusion.discussionVersion ∧
    (∀ id, conclusion.requirement = some id → nonblank id) ∧
    validReferenceList .task true conclusion.tasks ∧
    validReferenceList .correction false conclusion.corrections

theorem invalid_correction_reference_rejects_conclusion (nonblank : String → Prop)
    (taskId : String) (conclusion : TaskConclusionShape) (ref : Records.Reference)
    (included : ref ∈ conclusion.corrections) (wrongVersion : ref.version ≠ 1) :
    ¬ validTaskConclusion nonblank taskId conclusion :=
  fun valid => wrongVersion ((valid.2.2.2.1.2 ref included).2.2 rfl)

theorem task_conclusion_versions_cannot_decrease (nonblank : String → Prop) (taskId : String)
    (version : Nat) (before after : TaskConclusionShape)
    (valid : validTaskAcceptance nonblank taskId version [before, after]) :
    before.taskVersion ≤ after.taskVersion := by
  have ordered := valid.2.2.1
  simpa using ordered

structure DecisionShape where
  item : Planning.Item
  deferred : List String

structure LocalDiscussion where
  goal : String
  requirements : List Planning.Item
  constraints : List Planning.Item
  decisions : List DecisionShape
  pending : List (Discussion.Request × Bool)

def validDiscussion {Target : Type} (nonblank : String → Prop)
    (validTarget : Target → Prop) (snapshot : Discussion.Snapshot LocalDiscussion Target) : Prop :=
  let state := snapshot.current
  let requests := snapshot.requests.map Discussion.Request.id
  validVersionShape .discussion snapshot.control.version 0 ∧
  snapshot.requests ≠ [] ∧ Discussion.appendRequests nonblank [] snapshot.requests ∧
  (state.goal = "" ∨ nonblank state.goal) ∧
  snapshot.control.openRequests.Nodup ∧
  (∀ id ∈ snapshot.control.openRequests, id ∈ requests) ∧
  Planning.validItems nonblank state.requirements ∧
  Planning.validItems nonblank state.constraints ∧
  Planning.validItems nonblank (state.decisions.map DecisionShape.item) ∧
  (∀ decision ∈ state.decisions,
    Discussion.validDeferral (state.requirements.map Planning.Item.id) decision.deferred) ∧
  validQuestionHistory nonblank requests snapshot.questions ∧
  snapshot.control.unanswered = Discussion.unansweredIds snapshot.questions ∧
  snapshot.pendingHistory = state.pending.map Prod.fst ∧
  Discussion.appendRequests nonblank [] snapshot.pendingHistory ∧
  snapshot.control.pending = ((state.pending.filter fun item => !item.2).map fun item => item.1.id) ∧
  Discussion.validEvidence (snapshot.evidence.map Discussion.Evidence.target) snapshot.evidence
    (Discussion.confirms snapshot.requests snapshot.questions) ∧
  (∀ entry ∈ snapshot.evidence, validTarget entry.target) ∧
  (snapshot.control.status = .closed → Discussion.canClose snapshot.control) ∧
  validInitialDiscussion ⟨snapshot.control.version, snapshot.control.status, requests,
    snapshot.control.openRequests,
    state.goal.isEmpty && state.requirements.isEmpty && state.constraints.isEmpty &&
      state.decisions.isEmpty,
    !snapshot.questions.isEmpty, !state.pending.isEmpty, !snapshot.evidence.isEmpty⟩

def validCorrection (nonblank : String → Prop) (version : Nat)
    (target : Records.Reference) (statement reason : String) : Prop :=
  validVersionShape .correction version 0 ∧ target.key.kind ≠ .correction ∧
  0 < target.version ∧ nonblank statement ∧ nonblank reason

structure RevisionShape where
  reason : String
  affected : List String
  impacts : List (String × Option String)

def validTask (nonblank : String → Prop) (task : Planning.TaskSnapshot)
    (revision : Option RevisionShape) (retirement : Option String) : Prop :=
  validVersionShape .task task.version 0 ∧
  Planning.validSpecification nonblank task.id task.spec ∧
  validTaskLifecycle task.version task.status revision.isSome retirement.isSome ∧
  (∀ entry, revision = some entry → nonblank entry.reason ∧
    validAffectedCriteria (task.spec.criteria.map fun criterion => criterion.item.id) entry.affected ∧
    entry.impacts.Nodup ∧
    ∀ impact ∈ entry.impacts, ∀ id, impact.2 = some id → nonblank id) ∧
  (∀ reason, retirement = some reason → nonblank reason)

structure AttemptShape where
  attempt : Execution.Attempt
  changes : List String
  anomalies : List String
  verification : List String
  evidence : List String

def validExecution (nonblank : String → Prop) (version : Nat)
    (attempts : List AttemptShape) : Prop :=
  validAttempts version (fun entry => entry.attempt.id)
    (fun entry => 0 < entry.attempt.taskVersion ∧ nonblank entry.attempt.id ∧
      ∀ text ∈ entry.changes ++ entry.anomalies ++ entry.verification ++ entry.evidence,
        nonblank text) attempts

inductive LocalRecord where
  | discussion (snapshot : Discussion.Snapshot LocalDiscussion Discussion.StateTarget)
  | correction (version : Nat) (target : Records.Reference) (statement reason : String)
  | task (snapshot : Planning.TaskSnapshot) (revision : Option RevisionShape)
      (retirement : Option String)
  | execution (version : Nat) (attempts : List AttemptShape)
  | taskAcceptance (id : String) (version : Nat) (conclusions : List TaskConclusionShape)
  | requirementAcceptance (version : Nat) (conclusions : List RequirementConclusionShape)

def validLocalRecord (nonblank : String → Prop) : LocalRecord → Prop
  | .discussion snapshot => validDiscussion nonblank
    (fun target => match target with
      | .goal => True
      | .item _ id => nonblank id) snapshot
  | .correction version target statement reason =>
    validCorrection nonblank version target statement reason
  | .task snapshot revision retirement => validTask nonblank snapshot revision retirement
  | .execution version attempts => validExecution nonblank version attempts
  | .taskAcceptance id version conclusions => validTaskAcceptance nonblank id version conclusions
  | .requirementAcceptance version conclusions =>
    validRequirementAcceptance nonblank version conclusions

-- work-operations/repair.rs (validate_record, seal_record).
-- checkLocal abstracts parsing and single-record rules. The digest function can
-- fail to encode a locally valid record. Neither operation consumes a Store,
-- external evidence or an approval. Digest equality has no authenticity claim.
inductive DigestStatus where
  | notChecked | missing | valid | mismatch
  deriving DecidableEq

structure Validation where
  valid : Bool
  digestStatus : DigestStatus
  deriving DecidableEq

structure Envelope (Snapshot Digest : Type) where
  record : Snapshot
  digest : Digest

def status {Digest : Type} [DecidableEq Digest] (actual : Digest) :
    Option Digest → DigestStatus
  | none => .missing
  | some stored => if stored = actual then .valid else .mismatch

def sealRecord {Snapshot Digest : Type} (checkLocal : Snapshot → Bool)
    (recordDigest : Snapshot → Option Digest) (record : Snapshot) :
    Option (Envelope Snapshot Digest) :=
  if checkLocal record then (recordDigest record).map (Envelope.mk record) else none

def validate {Snapshot Digest : Type} [DecidableEq Digest] (checkLocal : Snapshot → Bool)
    (recordDigest : Snapshot → Option Digest) (record : Snapshot) (previous : Option Digest) :
    Validation :=
  match sealRecord checkLocal recordDigest record with
  | none => ⟨false, .notChecked⟩
  | some envelope => ⟨true, status envelope.digest previous⟩

theorem seal_preserves_record {Snapshot Digest : Type} (checkLocal : Snapshot → Bool)
    (recordDigest : Snapshot → Option Digest) (record : Snapshot)
    (envelope : Envelope Snapshot Digest) (sealed : sealRecord checkLocal recordDigest record =
      some envelope) : envelope.record = record := by
  unfold sealRecord at sealed
  split at sealed
  · cases h : recordDigest record <;> simp [h] at sealed
    cases sealed
    rfl
  · simp at sealed

theorem invalid_is_not_checked {Snapshot Digest : Type} [DecidableEq Digest]
    (checkLocal : Snapshot → Bool) (recordDigest : Snapshot → Option Digest)
    (record : Snapshot) (previous : Option Digest) (invalid : checkLocal record = false) :
    validate checkLocal recordDigest record previous = ⟨false, .notChecked⟩ := by
  simp [validate, sealRecord, invalid]

theorem mismatch_is_locally_valid {Snapshot Digest : Type} [DecidableEq Digest]
    (checkLocal : Snapshot → Bool) (recordDigest : Snapshot → Option Digest)
    (record : Snapshot) (stored actual : Digest) (localValid : checkLocal record = true)
    (encoded : recordDigest record = some actual) (mismatch : stored ≠ actual) :
    validate checkLocal recordDigest record (some stored) = ⟨true, .mismatch⟩ := by
  simp [validate, sealRecord, status, localValid, encoded, mismatch]

noncomputable def sealLocal {Digest : Type} (nonblank : String → Prop)
    (digest : LocalRecord → Option Digest) (record : LocalRecord) :
    Option (Envelope LocalRecord Digest) := by
  classical
  exact sealRecord (fun snapshot => decide (validLocalRecord nonblank snapshot)) digest record

theorem local_seal_keeps_payload_and_requires_validity {Digest : Type}
    (nonblank : String → Prop) (digest : LocalRecord → Option Digest) (record : LocalRecord)
    (envelope : Envelope LocalRecord Digest) (sealed : sealLocal nonblank digest record =
      some envelope) :
    envelope.record = record ∧ validLocalRecord nonblank record := by
  classical
  constructor
  · exact seal_preserves_record _ digest record envelope sealed
  · by_cases valid : validLocalRecord nonblank record
    · exact valid
    · simp [sealLocal, sealRecord, valid] at sealed

-- Source: skills/work/instructions/instructions.md, Formal record rules 1, 4 and 7.
-- The Host supplies authorization, backup, isolation and verification evidence.
-- Validate and Seal check a local record. Replacement requires independently
-- verified history and cross-record consistency as well as authorization.
def replacementReady (explicitAuthorization originalBackup isolatedWriters verifiedMeaning
    verifiedPinnedHistory verifiedCrossRecordConsistency : Prop) : Prop :=
  explicitAuthorization ∧ originalBackup ∧ isolatedWriters ∧ verifiedMeaning ∧
    verifiedPinnedHistory ∧ verifiedCrossRecordConsistency

theorem local_seal_cannot_authorize_replacing_originals (backup isolation meaning history consistent : Prop) :
    ¬ replacementReady False backup isolation meaning history consistent := by simp [replacementReady]

end AgentWorkKit.Work.Repair
