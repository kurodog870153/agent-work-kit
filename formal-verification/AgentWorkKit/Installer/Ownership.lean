module

public import AgentWorkKit.Installer.Identity

@[expose] public section

namespace AgentWorkKit.Installer.Ownership

-- os-scripts/{mac,windows}/installer/target/preflight and global-instructions/policy;
-- install-agent-work-kit-from-github-release entries (owned scratch cleanup).
-- Native readers establish physical safety separately from State validity.
inductive Target where
  | vacant | occupied | unsafeTarget
  deriving DecidableEq, Repr

def admissible : Target → Bool
  | .vacant | .occupied => true
  | .unsafeTarget => false

def takeOver {Payload : Type} (kind : Target) (before desired : Payload) : Bool × Payload :=
  if admissible kind then (true, desired) else (false, before)

theorem unsafe_target_is_preserved {Payload : Type} (a b : Payload) :
    takeOver .unsafeTarget a b = (false, a) := rfl

theorem legal_first_install_and_reinstall_exist :
    takeOver .vacant (none : Option Nat) (some 1) = (true, some 1) ∧
    takeOver .occupied (some 2) (some 1) = (true, some 1) := by decide

def globalPlan (enabled interactive : Bool) (target : GlobalTarget) : Action :=
  let key := if enabled then some target else none
  match Contract.policy.find? (fun row =>
      row.enabled == enabled && row.interactive == interactive && row.target == key) with
  | some row => row.action
  | none => .reject

def managed (action : Action) : Bool :=
  action == .install || action == .replace || action == .unchanged

def needsCopy (action : Action) : Bool :=
  action == .install || action == .replace

theorem copy_implies_managed (action : Action) :
    needsCopy action = true → managed action = true := by cases action <;> decide

theorem unchanged_is_managed_without_copy :
    managed .unchanged = true ∧ needsCopy .unchanged = false := by decide

def confirm (action : Action) (approved : Bool) : Action :=
  if action = .confirm then if approved then .replace else .skip else action

theorem unknown_content_requires_affirmative_confirmation (interactive approved : Bool) :
    confirm (globalPlan true interactive .unknownDifferent) approved = .replace ↔
      interactive = true ∧ approved = true := by cases interactive <;> cases approved <;> decide

def enabledChoice (previous overrideChoice : Option Bool) : Bool :=
  overrideChoice.getD (previous.getD true)

theorem disabled_global_does_not_inspect_target (i : Bool) (t : GlobalTarget) :
    globalPlan false i t = .skip := by cases i <;> rfl

theorem missing_global_is_installable (i : Bool) : globalPlan true i .absent = .install := by cases i <;> decide

theorem identical_global_is_unchanged (i : Bool) :
    globalPlan true i .identical = .unchanged := by cases i <;> decide

theorem known_owned_global_can_be_replaced (i : Bool) :
    globalPlan true i .ownedDifferent = .replace := by cases i <;> decide

theorem unknown_global_is_skipped_noninteractively :
    globalPlan true false .unknownDifferent = .skip := rfl

theorem unknown_global_needs_confirmation :
    globalPlan true true .unknownDifferent = .confirm := rfl

theorem declined_confirmation_does_not_replace : confirm .confirm false = .skip := rfl

theorem approved_confirmation_allows_replacement : confirm .confirm true = .replace := rfl

theorem unsafe_global_always_rejected (i : Bool) :
    globalPlan true i .unsafeTarget = .reject := by cases i <;> decide

theorem missing_valid_settings_enable_global_by_default : enabledChoice none none = true := rfl

theorem reinstall_inherits_valid_host_setting (previous : Bool) :
    enabledChoice (some previous) none = previous := rfl

theorem explicit_global_choice_has_priority (previous : Option Bool) (choice : Bool) :
    enabledChoice previous (some choice) = choice := rfl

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
