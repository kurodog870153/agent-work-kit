module

public import AgentWorkKit.CI.Evidence
public import Mathlib.Order.Max

@[expose] public section

namespace AgentWorkKit.Release.Version

-- version_guard.{candidate_context,validate_workspace,validate_lock};
-- test_version_guard.test_candidate_context_uses_explicit_event_baselines.
-- Commit tokens and ancestry are facts established by the fixed checkout/Git reader.
-- V is SemVer precedence (build metadata quotiented out), not a replacement parser.
-- A lawful order is supplied for the parsed values; no ordering of raw strings.
inductive Event
  | pull (base head : Nat) (targetsMain hasNumber : Bool)
  | push (before after : Nat) (mainRef : Bool)
  | unsupported
  deriving DecidableEq

def baseline : Event → Option Nat
  | .pull b _ _ _ => some b
  | .push b _ _ => some b
  | .unsupported => none

def context (ancestor : Nat → Nat → Prop) (expected checkout : Nat) : Event → Prop
  | .pull b h main number =>
    expected ≠ 0 ∧ checkout = expected ∧ b ≠ 0 ∧ h ≠ 0 ∧ b ≠ expected ∧
      main = true ∧ number = true ∧ ancestor b expected ∧ ancestor h expected
  | .push b a main =>
    expected ≠ 0 ∧ checkout = expected ∧ b ≠ 0 ∧ b ≠ expected ∧
      main = true ∧ a = expected ∧ ancestor b expected
  | .unsupported => False

theorem pull_uses_fixed_base (b h : Nat) (m n : Bool) :
    baseline (.pull b h m n) = some b := rfl

theorem push_uses_before (b a : Nat) (m : Bool) :
    baseline (.push b a m) = some b := rfl

theorem invalid_baseline_rejected {a : Nat → Nat → Prop} {e c b h : Nat} {m n : Bool}
    (bad : b = 0 ∨ b = e) :
    ¬ context a e c (.pull b h m n) ∧ ¬ context a e c (.push b h m) := by
  simp only [context]
  tauto

theorem pull_requires_both_ancestors {a : Nat → Nat → Prop} {e c b h : Nat}
    {m n : Bool} (v : context a e c (.pull b h m n)) : a b e ∧ a h e :=
  ⟨v.2.2.2.2.2.2.2.1, v.2.2.2.2.2.2.2.2⟩

theorem wrong_checkout_rejected {a : Nat → Nat → Prop} {e c : Nat} (ev : Event)
    (bad : c ≠ e) : ¬ context a e c ev := by
  cases ev <;> simp_all [context]

-- Candidate always uses cli/Cargo.toml; historical path compatibility belongs to
-- the Summary reader, not candidate authority. Members are expanded by glob reader.
structure Member where
  name : Nat
  inherits : Bool
  locked : Nat
  deriving DecidableEq

def workspace (authority : Bool) (manifest : Nat) (members : List Member)
    (lockNames : Finset Nat) (patternsNonempty : Bool) : Prop :=
  authority = true ∧ patternsNonempty = true ∧
  (members.map Member.name).Nodup ∧
  lockNames = (members.map Member.name).toFinset ∧
  ∀ m ∈ members, m.inherits = true ∧ m.locked = manifest

theorem member_versions_follow_manifest {a p : Bool} {v : Nat} {ms : List Member}
    {ls : Finset Nat} (h : workspace a v ms ls p) {m : Member} (hm : m ∈ ms) :
    m.inherits = true ∧ m.locked = v := h.2.2.2.2 m hm

theorem legacy_candidate_or_empty_pattern_rejected {a p : Bool} {v : Nat}
    {ms : List Member} {ls : Finset Nat} (bad : a = false ∨ p = false) :
    ¬ workspace a v ms ls p := by simp only [workspace]; rcases bad with h | h <;> simp [h]

variable {V : Type} [LinearOrder V]

def candidate (release baselineVersion : V) : Prop := baselineVersion < release

theorem candidate_strictly_increases {r b : V} (h : candidate r b) : r ≠ b :=
  ne_of_gt h

structure Versions (V : Type) where
  release : V
  workspace : Nat

def projectEligible (baselineVersion : V) (versions : Versions V) : Prop :=
  candidate versions.release baselineVersion

theorem workspace_update_preserves_release_eligibility (b : V) (versions : Versions V)
    (newWorkspace : Nat) :
    projectEligible b {versions with workspace := newWorkspace} ↔ projectEligible b versions :=
  Iff.rfl

-- release-management.md §1: the bump policy consumes verified main/occupied
-- versions and a requested successor function; it never increments current twice.
def bumpBase (main highestUsed : V) : V := max main highestUsed

def keep (main current : V) (occupied levelMatches : Bool) : Prop :=
  main < current ∧ occupied = false ∧ levelMatches = true

def proposed (main used current : V) (occupied levelOK : Bool) (next : V → V) : V :=
  if main < current ∧ occupied = false ∧ levelOK = true then current else next (bumpBase main used)

theorem bump_base_covers_main_and_used (m u : V) : m ≤ bumpBase m u ∧ u ≤ bumpBase m u :=
  ⟨le_max_left _ _, le_max_right _ _⟩

theorem valid_current_is_not_bumped_twice {m u c : V} {o l : Bool} (next : V → V)
    (h : keep m c o l) : proposed m u c o l next = c := by
  unfold keep at h
  simp [proposed, h]

theorem occupied_current_uses_authoritative_base (m u c : V) (l : Bool) (next : V → V) :
    proposed m u c true l next = next (max m u) := by simp [proposed, bumpBase]

-- API readers distinguish unknown from confirmed absence. Runs are exact matching
-- main-push histories for this commit, not every workflow in the repository.
inductive TagState | missing | points (commit : Nat) | unknown deriving DecidableEq
inductive ReleaseState | absent | draft | published | ambiguous | unknown deriving DecidableEq

structure Occupancy where
  runs : List Nat
  release : ReleaseState
  tag : TagState
  deriving DecidableEq

def available (tag release : Option Bool) : Prop := tag = some false ∧ release = some false

def attemptAllowed (o : Occupancy) (run attempt commit : Nat) (tagCreated : Bool) : Prop :=
  0 < attempt ∧ commit ≠ 0 ∧ o.runs = [run] ∧
  (o.release = .absent ∨ (o.release = .draft ∧ attempt ≠ 1)) ∧
  match o.tag with
  | .unknown => False
  | .missing => o.release = .absent ∧ tagCreated = false
  | .points sha => sha = commit ∧ (attempt ≠ 1 ∨ tagCreated = true)

theorem unknown_or_used_version_not_available (r : Option Bool) :
    ¬ available none r ∧ ¬ available (some true) r ∧ ¬ available r (some true) := by
  simp [available]

theorem other_run_or_unverifiable_history_rejected {o : Occupancy} {r a c : Nat} {t : Bool}
    (bad : o.runs ≠ [r]) : ¬ attemptAllowed o r a c t := fun h => bad h.2.2.1

theorem published_ambiguous_unknown_rejected {o : Occupancy} {r a c : Nat} {t : Bool}
    (bad : o.release = .published ∨ o.release = .ambiguous ∨ o.release = .unknown) :
    ¬ attemptAllowed o r a c t := by
  intro h
  rcases h.2.2.2.1 with h | ⟨h, _⟩ <;> rcases bad with b | b | b <;> simp_all

theorem first_attempt_cannot_claim_existing_draft {o : Occupancy} {r c : Nat} {t : Bool}
    (h : o.release = .draft) : ¬ attemptAllowed o r 1 c t := by simp [attemptAllowed, h]

theorem unknown_tag_rejected {o : Occupancy} {r a c : Nat} {t : Bool}
    (h : o.tag = .unknown) : ¬ attemptAllowed o r a c t := by simp [attemptAllowed, h]

theorem first_publish_and_same_run_recovery_reachable :
    attemptAllowed ⟨[42], .absent, .missing⟩ 42 1 9 false ∧
    attemptAllowed ⟨[42], .draft, .points 9⟩ 42 2 9 false ∧
    attemptAllowed ⟨[42], .absent, .points 9⟩ 42 1 9 true := by
  simp [attemptAllowed]

theorem duplicate_members_or_wrong_lock_rejected {a p : Bool} {v : Nat}
    {ms : List Member} {ls : Finset Nat}
    (bad : ¬ (ms.map Member.name).Nodup ∨ ls ≠ (ms.map Member.name).toFinset ∨
      ∃ m ∈ ms, m.inherits ≠ true ∨ m.locked ≠ v) : ¬ workspace a v ms ls p := by
  intro valid
  rcases bad with b | b | ⟨m, hm, b⟩
  · exact b valid.2.2.1
  · exact b valid.2.2.2.1
  · have member := valid.2.2.2.2 m hm
    exact b.elim (fun h => h member.1) (fun h => h member.2)

theorem mismatched_tag_commit_rejected {o : Occupancy} {r a c other : Nat} {t : Bool}
    (tag : o.tag = .points other) (bad : other ≠ c) : ¬ attemptAllowed o r a c t := by
  simp [attemptAllowed, tag, bad]

theorem missing_tag_cannot_recover_existing_draft {o : Occupancy} {r a c : Nat} {t : Bool}
    (tag : o.tag = .missing) (draft : o.release = .draft) : ¬ attemptAllowed o r a c t := by
  simp [attemptAllowed, tag, draft]

inductive Bump | patch | minor | major deriving DecidableEq

-- No inferred feature classification may silently select a larger increment.
def requestedBump : Option Bump → Bump := fun explicit => explicit.getD .patch

theorem unspecified_bump_is_patch : requestedBump none = .patch := rfl

theorem explicit_bump_is_preserved (b : Bump) : requestedBump (some b) = b := rfl

end AgentWorkKit.Release.Version
