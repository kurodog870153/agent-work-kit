module

public import Init

@[expose] public section

namespace AgentWorkKit.Global.Changes

-- Source: instructions/global-instructions.md §5–7.
-- Scope, authorization, ownership and observed outcomes are external inputs.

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

end AgentWorkKit.Global.Changes
