module

public import AgentWorkKit.Work.Records

@[expose] public section

namespace AgentWorkKit.Work.Correction

open Records

-- work-feature/usecase.rs (correction_candidate, correction_preview,
-- correction_apply) and work-operations/correction.rs (check_correction).
structure Draft where
  id : String
  target : Reference
  statement : String
  reason : String

def key (draft : Draft) : Key := ⟨.correction, draft.id⟩

def eligible {Payload : Type} (nonblank : String → Prop) (store : Store Payload)
    (draft : Draft) : Prop :=
  draft.target.key.kind ≠ .correction ∧
  (∃ value, read store draft.target = some value) ∧
  nonblank draft.statement ∧ nonblank draft.reason ∧ latest store (key draft) = 0

def approved {Encoded : Type} (encode : Draft → Encoded) (draft : Draft)
    (reviewed : Encoded) (observedLatest reviewedLatest : Nat) : Prop :=
  encode draft = reviewed ∧ observedLatest = reviewedLatest

theorem reviewed_version_conflict {Encoded : Type} (encode : Draft → Encoded) (draft : Draft)
    (reviewed : Encoded) (observedLatest reviewedLatest : Nat)
    (changed : observedLatest ≠ reviewedLatest) :
    ¬ approved encode draft reviewed observedLatest reviewedLatest :=
  fun accepted => changed accepted.2

theorem published_correction_preserves_target {Payload : Type} (store : Store Payload)
    (draft : Draft) (value old : Payload) (found : read store draft.target = some old) :
    read (append store (key draft) value) draft.target = some old :=
  append_preserves_read store (key draft) value draft.target old found

theorem correction_target_rejected {Payload : Type} (nonblank : String → Prop)
    (store : Store Payload) (draft : Draft) (kind : draft.target.key.kind = .correction) :
    ¬ eligible nonblank store draft :=
  fun allowed => allowed.1 kind

structure ReviewedDraft (Encoded : Type) where
  draft : Draft
  exactApproval : Encoded
  targetLatest : Nat

structure CorrectionState (Payload Encoded : Type) where
  store : Store Payload
  -- The caller retains the preview response. Apply only writes the Store.
  preview : Option (ReviewedDraft Encoded)

noncomputable def applyReviewed {Payload Encoded : Type} (nonblank : String → Prop)
    (encode : Draft → Encoded) (toRecord : Draft → Payload) (approval : Encoded)
    (state : CorrectionState Payload Encoded) : CorrectionState Payload Encoded := by
  classical
  exact match state.preview with
  | none => state
  | some review =>
    if eligible nonblank state.store review.draft ∧ approval = review.exactApproval ∧
        approved encode review.draft review.exactApproval
          (latest state.store review.draft.target.key) review.targetLatest
    then { state with store := append state.store (key review.draft) (toRecord review.draft) }
    else state

theorem incorrect_approval_keeps_correction_preview {Payload Encoded : Type}
    (nonblank : String → Prop) (encode : Draft → Encoded) (toRecord : Draft → Payload)
    (approval : Encoded) (state : CorrectionState Payload Encoded)
    (review : ReviewedDraft Encoded) (present : state.preview = some review)
    (wrong : approval ≠ review.exactApproval) :
    applyReviewed nonblank encode toRecord approval state = state := by
  simp [applyReviewed, present, wrong]

end AgentWorkKit.Work.Correction
