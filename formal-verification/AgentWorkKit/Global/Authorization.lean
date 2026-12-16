module

public import Init

@[expose] public section

namespace AgentWorkKit.Global.Authorization

-- Source: instructions/global-instructions.md §4 and §8.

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

end AgentWorkKit.Global.Authorization
