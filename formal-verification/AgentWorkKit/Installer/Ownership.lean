module

public import AgentWorkKit.Installer.Identity

@[expose] public section

namespace AgentWorkKit.Installer.Ownership

-- os-scripts/{mac,windows}/installer/target/preflight and global-instructions/policy;
-- install-agent-work-kit-from-github-release entries (owned scratch cleanup).
-- Safety/ownership classifications are observations of native readers, never
-- inferred merely from an occupied path or the existence of install-state.json.
inductive Target where
  | vacant | validManaged | unknown | legacy | invalidState | tampered | unsafeTarget
  deriving DecidableEq, Repr

def admissible : Target → Bool
  | .vacant | .validManaged => true
  | _ => false

def takeOver {Payload : Type} (kind : Target) (before desired : Payload) : Bool × Payload :=
  if admissible kind then (true, desired) else (false, before)

theorem invalid_target_is_preserved {Payload : Type} (k : Target) (a b : Payload)
    (invalid : admissible k = false) : takeOver k a b = (false, a) := by
  simp [takeOver, invalid]

theorem only_vacant_or_verified_managed_can_be_taken (k : Target)
    (accepted : admissible k = true) : k = .vacant ∨ k = .validManaged := by
  cases k <;> simp_all [admissible]

theorem legal_first_install_and_reinstall_exist :
    takeOver .vacant (none : Option Nat) (some 1) = (true, some 1) ∧
    takeOver .validManaged (some 1) (some 1) = (true, some 1) := by decide

inductive GlobalTarget where
  | absent | identical | ownedDifferent | unknownDifferent | unsafeTarget
  deriving DecidableEq, Repr

inductive Action where
  | skip | install | unchanged | replace | confirm | reject
  deriving DecidableEq, Repr

def globalPlan (enabled interactive : Bool) (target : GlobalTarget) : Action :=
  if !enabled then .skip else
    match target with
    | .absent => .install
    | .identical => .unchanged
    | .ownedDifferent => .replace
    | .unknownDifferent => if interactive then .confirm else .reject
    | .unsafeTarget => .reject

def confirm (action : Action) (approved : Bool) : Action :=
  if action = .confirm then if approved then .replace else .skip else action

def enabledChoice (first : Bool) (previous : Bool) (overrideChoice : Option Bool) : Bool :=
  overrideChoice.getD (first || previous)

theorem disabled_global_does_not_inspect_target (i : Bool) (t : GlobalTarget) :
    globalPlan false i t = .skip := rfl

theorem missing_global_is_installable (i : Bool) : globalPlan true i .absent = .install := rfl

theorem identical_global_is_unchanged (i : Bool) :
    globalPlan true i .identical = .unchanged := rfl

theorem known_owned_global_can_be_replaced (i : Bool) :
    globalPlan true i .ownedDifferent = .replace := rfl

theorem unknown_global_cannot_be_taken_noninteractively :
    globalPlan true false .unknownDifferent = .reject := rfl

theorem unknown_global_needs_confirmation :
    globalPlan true true .unknownDifferent = .confirm := rfl

theorem declined_confirmation_does_not_replace : confirm .confirm false = .skip := rfl

theorem approved_confirmation_allows_replacement : confirm .confirm true = .replace := rfl

theorem unsafe_global_always_rejected (i : Bool) :
    globalPlan true i .unsafeTarget = .reject := rfl

theorem first_install_enables_global_by_default : enabledChoice true false none = true := rfl

theorem reinstall_inherits_valid_host_setting (previous : Bool) :
    enabledChoice false previous none = previous := rfl

theorem explicit_global_choice_has_priority (first previous choice : Bool) :
    enabledChoice first previous (some choice) = choice := rfl

structure Scratch where
  currentFormat : Bool
  ownerKnown : Bool
  ownerAlive : Bool
  physicalSafe : Bool
  deriving DecidableEq, Repr

def removable (s : Scratch) : Bool :=
  s.currentFormat && s.ownerKnown && !s.ownerAlive && s.physicalSafe

def cleanScratch {Payload : Type} (s : Scratch) (content : Option Payload) : Option Payload :=
  if removable s then none else content

theorem unknown_scratch_is_preserved {Payload : Type} (s : Scratch) (p : Option Payload)
    (h : s.ownerKnown = false) : cleanScratch s p = p := by simp [cleanScratch, removable, h]

theorem legacy_scratch_is_preserved {Payload : Type} (s : Scratch) (p : Option Payload)
    (h : s.currentFormat = false) : cleanScratch s p = p := by simp [cleanScratch, removable, h]

theorem live_owner_scratch_is_preserved {Payload : Type} (s : Scratch) (p : Option Payload)
    (h : s.ownerAlive = true) : cleanScratch s p = p := by simp [cleanScratch, removable, h]

theorem abandoned_owned_scratch_can_be_cleaned {Payload : Type} (p : Option Payload) :
    cleanScratch ⟨true, true, false, true⟩ p = none := rfl

end AgentWorkKit.Installer.Ownership
