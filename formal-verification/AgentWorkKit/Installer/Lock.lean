module

public import AgentWorkKit.Installer.Identity

@[expose] public section

namespace AgentWorkKit.Installer.Lock

-- os-scripts/mac/installer/lock/native-lock.c and windows/installer/lock/mutex.ps1:
-- UID flock (exec inheritance) / SID Global mutex (abandoned acquisition).
-- An OS account has one lock irrespective of Host, target or login session.
-- Native exclusion and release on process death are trusted OS observations;
-- this model asserts no cross-account isolation of a shared physical target.
abbrev Locks := Nat → Option Nat

def acquire (locks : Locks) (user session : Nat) : Option Locks :=
  if locks user = none then some (Function.update locks user (some session)) else none

def release (locks : Locks) (user session : Nat) : Locks :=
  if locks user = some session then Function.update locks user none else locks

def held (locks : Locks) (user session : Nat) : Prop := locks user = some session

instance (locks : Locks) (user session : Nat) : Decidable (held locks user session) :=
  inferInstanceAs (Decidable (locks user = some session))

def guarded {State : Type} (locks : Locks) (user session : Nat)
    (before after : State) : State :=
  if held locks user session then after else before

theorem acquire_records_owner (locks next : Locks) (u s : Nat)
    (h : acquire locks u s = some next) : held next u s := by
  unfold acquire at h
  split at h
  · cases h
    simp [held]
  · contradiction

theorem same_user_cannot_acquire_twice (locks : Locks) (u s other : Nat)
    (h : held locks u s) : acquire locks u other = none := by
  change locks u = some s at h
  simp [acquire, h]

theorem one_user_has_one_owner (locks : Locks) (u a b : Nat)
    (ha : held locks u a) (hb : held locks u b) : a = b := by
  exact Option.some.inj (ha.symm.trans hb)

theorem no_lock_preserves_state {State : Type} (locks : Locks) (u s : Nat)
    (before after : State) (h : ¬held locks u s) :
    guarded locks u s before after = before := by simp [guarded, h]

theorem release_does_not_release_someone_else (locks : Locks) (u s : Nat)
    (h : ¬held locks u s) : release locks u s = locks := by simp [release, held] at *; simp_all

theorem exit_allows_reacquisition (locks : Locks) (u s next : Nat)
    (h : held locks u s) :
    acquire (release locks u s) u next =
      some (Function.update (release locks u s) u (some next)) := by
  change locks u = some s at h
  simp [acquire, release, h]

theorem different_users_have_independent_locks (locks : Locks) (u other s : Nat)
    (h : other ≠ u) : (Function.update locks u (some s)) other = locks other := by
  exact Function.update_of_ne h _ _

theorem normal_and_abnormal_release_are_reachable :
    acquire (fun _ => none) 1 10 ≠ none ∧
    acquire (release (Function.update (fun _ => none) 1 (some 10)) 1 10) 1 20 ≠ none := by
  simp [acquire, release]

end AgentWorkKit.Installer.Lock
