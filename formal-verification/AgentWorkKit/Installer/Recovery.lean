module

public import AgentWorkKit.Installer.Transaction

@[expose] public section

namespace AgentWorkKit.Installer.Recovery

open Identity Transaction

-- os-scripts/{mac,windows}/installer/transaction/transaction:
-- durable decision in installer_tx_recover/Restore-InstallerInterrupted;
-- external-file restore checks preserve unknown modification; current no-plan
-- transaction safety checks and per-participant failure/crash cases.
-- Safe is native evidence about plan format/target, physical files, backups
-- and ownership. It is not a premise asserting successful recovery. Each
-- restore IO may fail or publish before its return; progress records observed
-- per-participant publication, and confirmation is a separate fact.
inductive Result where
  | refused | unfinished | restored | published | cleanupWarning
  deriving DecidableEq, Repr

structure Report where
  result : Result
  actual : Snapshot
  journalRetained : Bool
  statePublished : Bool

def partialRestore (g : Bool) (old current : Snapshot) (progress : Component → Bool) : Snapshot :=
  fun c => if c ∈ required g ∧ progress c = true then old c else current c

-- External file recovery has a narrower ownership check than an internal
-- managed tree. A changed user file must not be overwritten even when a plan
-- and backup exist. Backup/physical/IO observations remain native facts.
def restoreExternal (old staged current : Option Nat) (backupSafe physicalSafe ioConfirmed : Bool) :
    Bool × Option Nat :=
  if backupSafe && physicalSafe && ioConfirmed &&
      decide (current = old ∨ current = staged ∨ current = none) then (true, old)
  else (false, current)

theorem unknown_external_file_is_not_overwritten (old staged current : Option Nat)
    (backup physical io : Bool) (unknown : current ≠ old ∧ current ≠ staged ∧ current ≠ none) :
    restoreExternal old staged current backup physical io = (false, current) := by
  simp [restoreExternal, unknown.1, unknown.2.1, unknown.2.2]

theorem unavailable_backup_or_unsafe_physical_file_is_preserved (old staged current : Option Nat)
    (backup physical io : Bool) (bad : backup = false ∨ physical = false) :
    restoreExternal old staged current backup physical io = (false, current) := by
  rcases bad with h | h <;> simp [restoreExternal, h]

theorem external_restore_can_fail_without_writing (old staged current : Option Nat)
    (backup physical : Bool) :
    restoreExternal old staged current backup physical false = (false, current) := by
  simp [restoreExternal]

theorem owned_external_file_can_be_restored (old staged : Option Nat) :
    restoreExternal old staged staged true true true = (true, old) := by
  simp [restoreExternal]

def externalFile (c : Component) : Bool :=
  c == .global

def protectedProgress (old staged current : Snapshot) (progress : Component → Bool)
    (c : Component) : Bool :=
  progress c && if externalFile c then (restoreExternal (old c) (staged c) (current c)
    true true true).1 else true

def protectedRestore (g : Bool) (old staged current : Snapshot)
    (progress : Component → Bool) : Snapshot :=
  partialRestore g old current (protectedProgress old staged current progress)

theorem protected_restore_preserves_unknown_external_file (g : Bool)
    (old staged current : Snapshot) (progress : Component → Bool) (c : Component)
    (external : externalFile c = true)
    (unknown : current c ≠ old c ∧ current c ≠ staged c ∧ current c ≠ none) :
    protectedRestore g old staged current progress c = current c := by
  simp [protectedRestore, partialRestore, protectedProgress, external,
    unknown_external_file_is_not_overwritten _ _ _ true true true unknown]

theorem protected_complete_restore_matches_old (g : Bool) (old staged current : Snapshot)
    (known : ∀ c ∈ required g, externalFile c = true →
      current c = old c ∨ current c = staged c ∨ current c = none) :
    agrees g (protectedRestore g old staged current (fun _ => true)) old := by
  intro c hc
  by_cases external : externalFile c = true
  · have good := known c hc external
    simp [protectedRestore, partialRestore, protectedProgress, external, hc, restoreExternal, good]
  · simp [protectedRestore, partialRestore, protectedProgress, external, hc]

def recoveryDirection (committed : Bool) : String :=
  let key := if committed then "committed" else "uncommitted"
  ((Contract.transactions.find? (fun row => row.kind == "recovery" && row.name == key)).map
    Contract.TransactionRow.classification).getD "reject"

@[simp] theorem marker_selects_finish (committed : Bool) :
    (recoveryDirection committed == "finish") = committed := by cases committed <;> rfl

theorem absent_marker_selects_rollback : recoveryDirection false = "rollback" := rfl

def nativeExit : Result → Nat
  | .restored | .published => 0
  | _ => 1

theorem cleanup_failure_is_not_success : nativeExit .cleanupWarning = 1 := rfl

noncomputable def recover (g committed locked safe confirmed publicationChecked cleanup : Bool)
    (old desired current : Snapshot) (progress : Component → Bool) : Report := by
  classical
  exact if !locked || !safe then ⟨.refused, current, true, false⟩ else
    if recoveryDirection committed == "finish" then
      if agrees g current desired ∧ publicationChecked = true then
        if cleanup then ⟨.published, current, false, true⟩
        else ⟨.cleanupWarning, current, true, true⟩
      else ⟨.unfinished, current, true, false⟩
    else
      let restored := protectedRestore g old desired current progress
      if confirmed = true ∧ agrees g restored old then
        ⟨.restored, restored, false, false⟩
      else ⟨.unfinished, restored, true, false⟩

theorem unsafe_or_unlocked_recovery_preserves_current (g commit lock safe done pub clean : Bool)
    (old new current : Snapshot) (progress : Component → Bool)
    (bad : lock = false ∨ safe = false) :
    recover g commit lock safe done pub clean old new current progress =
      ⟨.refused, current, true, false⟩ := by
  classical
  rcases bad with h | h <;> simp [recover, h]

theorem committed_recovery_never_rolls_back_payload (g lock safe done pub clean : Bool)
    (old new current : Snapshot) (progress : Component → Bool) :
    (recover g true lock safe done pub clean old new current progress).actual = current := by
  classical
  by_cases blocked : (!lock || !safe) = true
  · simp [recover, blocked]
  · by_cases checked : agrees g current new ∧ pub = true
    · cases clean <;> simp [recover, blocked, checked]
    · simp [recover, blocked, checked]

theorem uncommitted_recovery_never_publishes_new_state (g lock safe done pub clean : Bool)
    (old new current : Snapshot) (progress : Component → Bool) :
    (recover g false lock safe done pub clean old new current progress).statePublished = false := by
  classical
  by_cases blocked : (!lock || !safe) = true
  · simp [recover, blocked]
  · by_cases restored : done = true ∧ agrees g (protectedRestore g old new current progress) old
    · simp [recover, blocked, restored]
    · simp [recover, blocked, restored]

theorem whole_recovery_preserves_unknown_external_file (g commit lock safe done pub clean : Bool)
    (old new current : Snapshot) (progress : Component → Bool) (c : Component)
    (external : externalFile c = true)
    (unknown : current c ≠ old c ∧ current c ≠ new c ∧ current c ≠ none) :
    (recover g commit lock safe done pub clean old new current progress).actual c = current c := by
  classical
  cases commit with
  | true => rw [committed_recovery_never_rolls_back_payload]
  | false =>
    by_cases blocked : (!lock || !safe) = true
    · simp [recover, blocked]
    · by_cases restored : done = true ∧ agrees g (protectedRestore g old new current progress) old
      · simp [recover, blocked, restored,
          protected_restore_preserves_unknown_external_file g old new current progress c external unknown]
      · simp [recover, blocked, restored,
          protected_restore_preserves_unknown_external_file g old new current progress c external unknown]

theorem recovery_progress_preserves_unrelated_participant (g : Bool)
    (old current : Snapshot) (p : Component → Bool) (c : Component)
    (outside : c ∉ required g) : partialRestore g old current p c = current c := by
  simp [partialRestore, outside]

theorem failed_restore_does_not_assume_original_restored (g : Bool)
    (old current : Snapshot) (c : Component) :
    partialRestore g old current (fun _ => false) c = current c := by simp [partialRestore]

theorem complete_restore_matches_old (g : Bool) (old current : Snapshot) :
    agrees g (partialRestore g old current (fun _ => true)) old := by
  intro c hc
  simp [partialRestore, hc]

theorem unconfirmed_restore_retains_recovery_information (g pub clean : Bool)
    (old new current : Snapshot) (progress : Component → Bool) :
    (recover g false true true false pub clean old new current progress).journalRetained = true ∧
    (recover g false true true false pub clean old new current progress).result = .unfinished := by
  classical
  simp [recover]

theorem committed_publication_failure_retains_new_and_evidence (g done clean : Bool)
    (old new current : Snapshot) (progress : Component → Bool) :
    recover g true true true done false clean old new current progress =
      ⟨.unfinished, current, true, false⟩ := by
  classical
  simp [recover]

theorem external_modification_blocks_committed_publication (g done pub clean : Bool)
    (old new current : Snapshot) (progress : Component → Bool)
    (changed : ¬agrees g current new) :
    recover g true true true done pub clean old new current progress =
      ⟨.unfinished, current, true, false⟩ := by
  classical
  simp [recover, changed]

theorem cleanup_only_failure_may_warn_success (g done : Bool)
    (old new current : Snapshot) (progress : Component → Bool)
    (verified : agrees g current new) :
    recover g true true true done true false old new current progress =
      ⟨.cleanupWarning, current, true, true⟩ := by
  classical
  simp [recover, verified]

theorem verified_committed_recovery_finishes_new (g done : Bool)
    (old new current : Snapshot) (progress : Component → Bool)
    (verified : agrees g current new) :
    recover g true true true done true true old new current progress =
      ⟨.published, current, false, true⟩ := by
  classical
  simp [recover, verified]

theorem safe_confirmed_precommit_recovery_restores_old (g pub clean : Bool)
    (old new current : Snapshot)
    (known : ∀ c ∈ required g, externalFile c = true →
      current c = old c ∨ current c = new c ∨ current c = none) :
    (recover g false true true true pub clean old new current (fun _ => true)).result = .restored ∧
    agrees g (recover g false true true true pub clean old new current (fun _ => true)).actual old := by
  classical
  simp [recover, protected_complete_restore_matches_old g old new current known]

-- Small explicit legal/failed/refused/partial/recovered witnesses with distinct
-- old and new content; no witness identifies failure with successful rollback.
theorem recovery_and_refusal_are_reachable :
    let old : Snapshot := fun _ => some 1
    let new : Snapshot := fun _ => some 2
    (recover false false true false true false true old new new (fun _ => true)).result = .refused ∧
    (recover false false true true false false true old new new (fun _ => false)).result = .unfinished ∧
    (recover false false true true true false true old new new (fun _ => true)).result = .restored ∧
    (recover false true true true true true false old new new (fun _ => false)).result = .cleanupWarning := by
  classical
  simp [recover, agrees, protectedRestore, partialRestore, protectedProgress, restoreExternal]

end AgentWorkKit.Installer.Recovery
