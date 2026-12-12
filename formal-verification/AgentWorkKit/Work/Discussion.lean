module

public import AgentWorkKit.Work.Records

@[expose] public section

namespace AgentWorkKit.Work.Discussion

-- work-operations/discussion.rs (check_answer and apply_round).
-- References range over already recorded user requests, including additions
-- in the current candidate. Actual source attribution is a Host obligation.
structure Answer where
  optionId : Option String
  text : Option String
  requestId : Option String

structure Question where
  id : String
  text : String
  options : List String
  optionText : String → String
  recommendation : Option String
  answer : Option Answer

def validQuestionShape (nonblank : String → Prop) (question : Question) : Prop :=
  nonblank question.id ∧ nonblank question.text ∧ question.options.Nodup ∧
  (∀ id ∈ question.options, nonblank id ∧ nonblank (question.optionText id)) ∧
  ∀ id, question.recommendation = some id → id ∈ question.options

def Answer.Valid (nonblank : String → Prop) (options requests : List String)
    (answer : Answer) : Prop :=
  (∀ id, answer.optionId = some id → id ∈ options) ∧
  (∀ text, answer.text = some text → nonblank text) ∧
  (∀ id, answer.requestId = some id → id ∈ requests) ∧
  (answer.text = none ∨ answer.requestId = none) ∧
  (answer.optionId.isSome ∨ answer.text.isSome ∨ answer.requestId.isSome)

inductive Reply (nonblank : String → Prop) (requests : List String) (questionId : String)
    (answer : Answer) : Question → Question → Prop where
  | record {question : Question} :
      question.id = questionId →
      question.answer = none →
      answer.Valid nonblank question.options requests →
      Reply nonblank requests questionId answer question { question with answer := some answer }

theorem reply_keeps_request_reference (nonblank : String → Prop) (requests : List String)
    (questionId id : String) (answer : Answer) (before after : Question)
    (reply : Reply nonblank requests questionId answer before after)
    (reference : answer.requestId = some id) :
    id ∈ requests ∧ answer.text = none ∧ after.answer = some answer := by
  cases reply with
  | record _ _ valid =>
    refine ⟨valid.2.2.1 id reference, ?_, rfl⟩
    rcases valid.2.2.2.1 with textAbsent | requestAbsent
    · exact textAbsent
    · simp [reference] at requestAbsent

theorem reply_cannot_repeat (nonblank : String → Prop) (requests : List String)
    (questionId : String) (first second : Answer) (before after final : Question)
    (reply : Reply nonblank requests questionId first before after) :
    ¬ Reply nonblank requests questionId second after final := by
  cases reply
  intro repeated
  cases repeated with
  | record _ absent _ => simp at absent

theorem empty_answer_rejected (nonblank : String → Prop) (options requests : List String) :
    ¬ (Answer.mk none none none).Valid nonblank options requests := by
  simp [Answer.Valid]

structure Request where
  id : String
  text : String

def appendRequests (nonblank : String → Prop) (prior additions : List Request) : Prop :=
  ((prior ++ additions).map Request.id).Nodup ∧
  ∀ request ∈ additions, nonblank request.id ∧ nonblank request.text

theorem append_requests_preserves_text (prior additions : List Request) :
    (prior ++ additions).take prior.length = prior := by simp

theorem duplicate_request_rejected (nonblank : String → Prop) (prior additions : List Request)
    (duplicate : ¬ ((prior ++ additions).map Request.id).Nodup) :
    ¬ appendRequests nonblank prior additions :=
  fun accepted => duplicate accepted.1

inductive Status where
  | open | closed
  deriving DecidableEq

structure RoundState where
  version : Nat
  status : Status
  unanswered : List String
  pending : List String
  openRequests : List String

def canClose (candidate : RoundState) : Prop :=
  candidate.unanswered = [] ∧ candidate.pending = [] ∧ candidate.openRequests = []

-- The candidate is the state after request, question, evidence and pending
-- changes have been validated. Liveness is checked against that candidate.
def roundAllowed (base candidate : RoundState) (expected : Nat)
    (reopen close substantive : Bool) : Prop :=
  expected = base.version ∧
  (reopen = true ↔ base.status = .closed) ∧
  candidate.version = base.version + 1 ∧
  candidate.status = (if close then .closed else .open) ∧
  candidate.unanswered.length ≤ 1 ∧
  (close = true → canClose candidate) ∧ substantive = true

theorem stale_round_rejected (base candidate : RoundState) (expected : Nat)
    (reopen close substantive : Bool) (stale : expected ≠ base.version) :
    ¬ roundAllowed base candidate expected reopen close substantive :=
  fun allowed => stale allowed.1

theorem open_request_blocks_close (base candidate : RoundState) (expected : Nat)
    (reopen substantive : Bool) (outstanding : candidate.openRequests ≠ []) :
    ¬ roundAllowed base candidate expected reopen true substantive :=
  fun allowed => outstanding ((allowed.2.2.2.2.2.1 rfl).2.2)

theorem resolved_discussion_can_close :
    roundAllowed ⟨1, .open, [], [], ["request"]⟩ ⟨2, .closed, [], [], []⟩
      1 false true true := by
  simp [roundAllowed, canClose]

-- discussion.rs (change_items, check_evidence, check_deferrals). Run this
-- model per item kind, so the same identifier can exist in different kinds.
inductive ItemChange (Item : Type) where
  | add (value : Item)
  | update (value : Item)
  | remove

def changeAllowed {Item : Type} (items : String → Option Item) (used : List String)
    (key : String) (change : ItemChange Item) : Prop :=
  match change with
  | .add _ => key ∉ used ∧ items key = none
  | .update value => ∃ previous, items key = some previous ∧ previous ≠ value
  | .remove => (items key).isSome

def changeItem {Item : Type} (items : String → Option Item) (key : String)
    (change : ItemChange Item) : String → Option Item :=
  fun id => if id = key then
    match change with
    | .add value | .update value => some value
    | .remove => none
  else items id

theorem unaffected_item_preserved {Item : Type} (items : String → Option Item)
    (target other : String) (change : ItemChange Item) (distinct : other ≠ target) :
    changeItem items target change other = items other := by
  simp [changeItem, distinct]

theorem historical_id_cannot_be_added_again {Item : Type} (items : String → Option Item)
    (used : List String) (id : String) (value : Item) (historical : id ∈ used) :
    ¬ changeAllowed items used id (.add value) :=
  fun accepted => accepted.1 historical

structure Evidence (Target Reference : Type) where
  target : Target
  references : List Reference

def validEvidence {Target Reference : Type} (targets : List Target)
    (entries : List (Evidence Target Reference)) (existsInRound : Reference → Prop) : Prop :=
  (entries.map Evidence.target).Nodup ∧
  (∀ target, target ∈ targets ↔ target ∈ entries.map Evidence.target) ∧
  ∀ entry ∈ entries, entry.references ≠ [] ∧ entry.references.Nodup ∧
    ∀ ref ∈ entry.references, existsInRound ref

theorem missing_evidence_rejected {Target Reference : Type} (targets : List Target)
    (entries : List (Evidence Target Reference)) (existsInRound : Reference → Prop)
    (target : Target) (changed : target ∈ targets) (missing : target ∉ entries.map Evidence.target) :
    ¬ validEvidence targets entries existsInRound :=
  fun valid => missing ((valid.2.1 target).mp changed)

def validDeferral (requirements deferred : List String) : Prop :=
  deferred.Nodup ∧ ∀ id ∈ deferred, id ∈ requirements

theorem unknown_deferral_rejected (requirements deferred : List String)
    (id : String) (selected : id ∈ deferred) (unknown : id ∉ requirements) :
    ¬ validDeferral requirements deferred :=
  fun valid => unknown (valid.2 id selected)

-- discussion.rs (apply_round): user evidence is a recorded request or a
-- recorded reply. The Host is responsible for honest input attribution.
inductive Confirmation where
  | request (id : String)
  | answer (questionId : String)
  | external (id : String)

def confirms (requests : List Request) (questions : List Question) : Confirmation → Prop
  | .request id => id ∈ requests.map Request.id
  | .answer id => ∃ question ∈ questions, question.id = id ∧ question.answer.isSome
  | .external _ => False

theorem external_confirmation_rejected (requests : List Request) (questions : List Question)
    (id : String) : ¬ confirms requests questions (.external id) := fun impossible => impossible

def unansweredIds (questions : List Question) : List String :=
  (questions.filter fun question => question.answer.isNone).map Question.id

inductive RecordReply (nonblank : String → Prop) (requests : List String)
    (id : String) (answer : Answer) : List Question → List Question → Prop where
  | record (earlier later : List Question) {before after : Question} :
      Reply nonblank requests id answer before after →
      RecordReply nonblank requests id answer
        (earlier ++ before :: later) (earlier ++ after :: later)

def questionSequence (nonblank : String → Prop) (requests : List String)
    (prior : List Question) (reply : Option (String × Answer)) (ask : Option Question)
    (next : List Question) : Prop :=
  ∃ answered,
    (match reply with
    | none => answered = prior
    | some (id, answer) => RecordReply nonblank requests id answer prior answered) ∧
    (match ask with
    | none => next = answered
    | some question =>
      unansweredIds answered = [] ∧ question.id ∉ answered.map Question.id ∧
      validQuestionShape nonblank question ∧ question.answer = none ∧
      next = answered ++ [question])

def resolveIds (outstanding resolved remaining : List String) : Prop :=
  resolved.Nodup ∧ (∀ id ∈ resolved, id ∈ outstanding) ∧
  remaining = outstanding.filter (fun id => !resolved.contains id)

theorem cannot_resolve_unknown_id (outstanding resolved remaining : List String) (id : String)
    (selected : id ∈ resolved) (unknown : id ∉ outstanding) :
    ¬ resolveIds outstanding resolved remaining :=
  fun valid => unknown (valid.2.1 id selected)

structure Snapshot (State Target : Type) where
  control : RoundState
  requests : List Request
  questions : List Question
  pendingHistory : List Request
  current : State
  evidence : List (Evidence Target Confirmation)

structure RoundEdit where
  expected : Nat
  reopen : Bool
  close : Bool
  requests : List Request
  reply : Option (String × Answer)
  ask : Option Question
  resolveRequests : List String
  resolvePending : List String
  pending : List Request

def validRound {State Target : Type} (nonblank : String → Prop)
    (stateChange : State → State → List Target → Prop)
    (base next : Snapshot State Target) (edit : RoundEdit) : Prop :=
  roundAllowed base.control next.control edit.expected edit.reopen edit.close true ∧
  appendRequests nonblank base.requests edit.requests ∧
  next.requests = base.requests ++ edit.requests ∧
  questionSequence nonblank (next.requests.map Request.id)
    base.questions edit.reply edit.ask next.questions ∧
  next.control.unanswered = unansweredIds next.questions ∧
  resolveIds (base.control.openRequests ++ edit.requests.map Request.id)
    edit.resolveRequests next.control.openRequests ∧
  appendRequests nonblank base.pendingHistory edit.pending ∧
  next.pendingHistory = base.pendingHistory ++ edit.pending ∧
  (∃ remaining, resolveIds base.control.pending edit.resolvePending remaining ∧
    next.control.pending = remaining ++ edit.pending.map Request.id) ∧
  (∃ targets, stateChange base.current next.current targets ∧
    validEvidence targets next.evidence (confirms next.requests next.questions) ∧
    (base.control.status ≠ next.control.status ∨
      edit.requests ≠ [] ∨ edit.reply.isSome ∨ edit.ask.isSome ∨
      edit.resolveRequests ≠ [] ∨ edit.resolvePending ≠ [] ∨ edit.pending ≠ [] ∨ targets ≠ []))

theorem repeating_closed_status_without_changes_is_rejected {State Target : Type}
    (nonblank : String → Prop) (stateChange : State → State → List Target → Prop)
    (base next : Snapshot State Target) (expected : Nat)
    (sameStatus : base.control.status = next.control.status)
    (noChanges : ∀ targets, stateChange base.current next.current targets → targets = []) :
    ¬ validRound nonblank stateChange base next
      ⟨expected, true, true, [], none, none, [], [], []⟩ := by
  intro allowed
  obtain ⟨targets, changed, _, substantive⟩ := allowed.2.2.2.2.2.2.2.2.2
  simp [sameStatus, noChanges targets changed] at substantive

noncomputable def publishRound {State Target : Type} (nonblank : String → Prop)
    (stateChange : State → State → List Target → Prop)
    (store : Records.Store (Snapshot State Target)) (id : String)
    (base next : Snapshot State Target) (edit : RoundEdit) :
    Records.Store (Snapshot State Target) := by
  classical
  let key : Records.Key := ⟨.discussion, id⟩
  exact if validRound nonblank stateChange base next edit ∧
      Records.latest store key = edit.expected ∧ Records.read store ⟨key, edit.expected⟩ = some base
    then Records.append store key next else store

theorem invalid_round_preserves_store {State Target : Type} (nonblank : String → Prop)
    (stateChange : State → State → List Target → Prop)
    (store : Records.Store (Snapshot State Target)) (id : String)
    (base next : Snapshot State Target) (edit : RoundEdit)
    (invalid : ¬ validRound nonblank stateChange base next edit) :
    publishRound nonblank stateChange store id base next edit = store := by
  simp [publishRound, invalid]

theorem published_round_keeps_previous_versions {State Target : Type}
    (nonblank : String → Prop) (stateChange : State → State → List Target → Prop)
    (store : Records.Store (Snapshot State Target)) (id : String)
    (base next old : Snapshot State Target) (edit : RoundEdit) (ref : Records.Reference)
    (found : Records.read store ref = some old) :
    Records.read (publishRound nonblank stateChange store id base next edit) ref = some old := by
  classical
  simp only [publishRound]
  split
  · exact Records.append_preserves_read store _ next ref old found
  · exact found

theorem direct_confirmation_closes_without_questions :
    validRound (fun text => text ≠ "")
      (fun before after (targets : List Unit) =>
        before = false ∧ after = true ∧ targets = [()])
      ⟨⟨1, .open, [], [], ["original"]⟩, [⟨"original", "Confirm this request"⟩],
        [], [], false, []⟩
      ⟨⟨2, .closed, [], [], []⟩, [⟨"original", "Confirm this request"⟩],
        [], [], true, [⟨(), [.request "original"]⟩]⟩
      ⟨1, false, true, [], none, none, ["original"], [], []⟩ := by
  simp [validRound, roundAllowed, canClose, appendRequests, questionSequence,
    unansweredIds, resolveIds, validEvidence, confirms]

inductive ItemKind where
  | requirement | constraint | decision
  deriving DecidableEq

inductive StateTarget where
  | goal | item (kind : ItemKind) (id : String)

structure StateItem where
  id : String
  text : String
  deferred : List String

structure CurrentState where
  goal : String
  items : ItemKind → List StateItem

structure StateEdit where
  goal : Option String
  items : ItemKind → List (String × ItemChange StateItem)

def updatedItem (changes : List (String × ItemChange StateItem)) (prior : StateItem) :
    Option StateItem :=
  match changes.find? (fun entry => entry.1 == prior.id) with
  | some (_, .update next) => some next
  | some (_, .remove) => none
  | _ => some prior

def addedItem : String × ItemChange StateItem → Option StateItem
  | (_, .add next) => some next
  | _ => none

def validItemEdits (nonblank : String → Prop) (used : List String)
    (prior : List StateItem) (changes : List (String × ItemChange StateItem)) : Prop :=
  (changes.map Prod.fst).Nodup ∧
  ∀ entry ∈ changes,
    changeAllowed (fun id => prior.find? (·.id == id)) used entry.1 entry.2 ∧
    match entry.2 with
    | .add next | .update next => next.id = entry.1 ∧ nonblank next.id ∧ nonblank next.text
    | .remove => True

def stateTransition (nonblank : String → Prop) (history : List CurrentState) (edit : StateEdit)
    (base candidate : CurrentState) (targets : List StateTarget) : Prop :=
  (∀ goal, edit.goal = some goal → nonblank goal) ∧
  candidate.goal = edit.goal.getD base.goal ∧
  (∀ kind, validItemEdits nonblank (history.flatMap (fun prior =>
      (prior.items kind).map StateItem.id)) (base.items kind) (edit.items kind) ∧
    candidate.items kind =
      (base.items kind).filterMap (updatedItem (edit.items kind)) ++
      (edit.items kind).filterMap addedItem) ∧
  (∀ decision ∈ candidate.items .decision,
    validDeferral ((candidate.items .requirement).map StateItem.id) decision.deferred) ∧
  (StateTarget.goal ∈ targets ↔ candidate.goal ≠ base.goal) ∧
  ∀ kind id, StateTarget.item kind id ∈ targets ↔ id ∈ (edit.items kind).map Prod.fst

theorem untouched_state_item_is_retained (changes : List (String × ItemChange StateItem))
    (prior : StateItem) (untouched : ∀ entry ∈ changes, entry.1 ≠ prior.id) :
    updatedItem changes prior = some prior := by
  unfold updatedItem
  cases found : changes.find? (fun entry => entry.1 == prior.id) with
  | none => rfl
  | some entry =>
    have included := List.mem_of_find?_eq_some found
    have equal := List.find?_some found
    exact False.elim (untouched entry included (beq_iff_eq.mp equal))

abbrev RoundStore := Records.Store (Snapshot CurrentState StateTarget)

def initialSnapshot (requests : List Request) : Snapshot CurrentState StateTarget :=
  ⟨⟨1, .open, [], [], requests.map Request.id⟩, requests, [], [], ⟨"", fun _ => []⟩, []⟩

theorem initial_snapshot_keeps_original_requests (requests : List Request) :
    (initialSnapshot requests).requests = requests ∧
    (initialSnapshot requests).control.openRequests = requests.map Request.id :=
  ⟨rfl, rfl⟩

noncomputable def applyRound (nonblank : String → Prop) (store : RoundStore) (id : String)
    (base next : Snapshot CurrentState StateTarget) (edit : RoundEdit) (stateEdit : StateEdit) :
    RoundStore :=
  let history := (store ⟨.discussion, id⟩).map Snapshot.current
  publishRound nonblank (stateTransition nonblank history stateEdit) store id base next edit

theorem discussion_round_preserves_formal_history (nonblank : String → Prop)
    (store : RoundStore) (id : String) (base next old : Snapshot CurrentState StateTarget)
    (edit : RoundEdit) (stateEdit : StateEdit) (ref : Records.Reference)
    (historical : Records.read store ref = some old) :
    Records.read (applyRound nonblank store id base next edit stateEdit) ref = some old :=
  published_round_keeps_previous_versions nonblank _ store id base next old edit ref historical

theorem accepted_round_publishes_next_version (nonblank : String → Prop)
    (store : RoundStore) (id : String) (base next : Snapshot CurrentState StateTarget)
    (edit : RoundEdit) (stateEdit : StateEdit)
    (valid : validRound nonblank
      (stateTransition nonblank ((store ⟨.discussion, id⟩).map Snapshot.current) stateEdit)
      base next edit)
    (current : Records.latest store ⟨.discussion, id⟩ = edit.expected)
    (found : Records.read store ⟨⟨.discussion, id⟩, edit.expected⟩ = some base) :
    Records.read (applyRound nonblank store id base next edit stateEdit)
        ⟨⟨.discussion, id⟩, edit.expected + 1⟩ = some next := by
  simp only [applyRound, publishRound, valid, current, found, and_self, ite_true]
  rw [← current]
  exact Records.append_reads_next store ⟨.discussion, id⟩ next

structure RoundOperation where
  id : String
  base : Snapshot CurrentState StateTarget
  candidate : Snapshot CurrentState StateTarget
  edit : RoundEdit
  stateEdit : StateEdit

noncomputable def applyRounds (nonblank : String → Prop) (store : RoundStore)
    (rounds : List RoundOperation) : RoundStore :=
  rounds.foldl (fun current round =>
    applyRound nonblank current round.id round.base round.candidate round.edit round.stateEdit) store

theorem discussion_sequence_keeps_fixed_versions (nonblank : String → Prop)
    (store : RoundStore) (rounds : List RoundOperation) (ref : Records.Reference)
    (snapshot : Snapshot CurrentState StateTarget)
    (found : Records.read store ref = some snapshot) :
    Records.read (applyRounds nonblank store rounds) ref = some snapshot := by
  induction rounds generalizing store with
  | nil => exact found
  | cons round rest ih =>
    exact ih _ (discussion_round_preserves_formal_history nonblank store round.id round.base
      round.candidate snapshot round.edit round.stateEdit ref found)

-- check_close requires all three collections to be empty independently.
theorem unresolved_pending_blocks_close (candidate : RoundState)
    (outstanding : candidate.pending ≠ []) : ¬ canClose candidate :=
  fun allowed => outstanding allowed.2.1

theorem unanswered_question_blocks_close (candidate : RoundState)
    (outstanding : candidate.unanswered ≠ []) : ¬ canClose candidate :=
  fun allowed => outstanding allowed.1

end AgentWorkKit.Work.Discussion
