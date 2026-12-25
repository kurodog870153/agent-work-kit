module

public import AgentWorkKit.Installer.Ownership

@[expose] public section

namespace AgentWorkKit.Installer.Entry

open Identity

-- os-scripts/{mac,windows}/install-agent-work-kit-from-* entries and integrity verifiers;
-- native/test_downloader_entry.py, test_installer_exit.py and parser suites.
-- Tokens below denote native observed physical files and their digests. They
-- are not a second implementation of ZIP, JSON, path normalization or SHA.
structure File where
  path : Nat
  digest : Nat
  deriving DecidableEq, Repr

def manifestValid (manifest actual : List File) (safe : File → Prop) : Prop :=
  manifest ≠ [] ∧ (manifest.map File.path).Nodup ∧
    manifest.Perm actual ∧ ∀ f ∈ actual, safe f

noncomputable def verifyManifest (manifest actual : List File) (safe : File → Prop) : Bool := by
  classical
  exact if manifestValid manifest actual safe then true else false

theorem verified_manifest_has_exact_files (m a : List File) (safe : File → Prop)
    (h : verifyManifest m a safe = true) : m.Perm a := by
  classical
  have v : manifestValid m a safe := by simpa [verifyManifest] using h
  exact v.2.2.1

theorem unsafe_member_rejects (m a : List File) (safe : File → Prop)
    (f : File) (hf : f ∈ a) (bad : ¬safe f) : verifyManifest m a safe = false := by
  classical
  have h : ¬manifestValid m a safe := fun h => bad (h.2.2.2 f hf)
  simp [verifyManifest, h]

theorem mismatched_or_tampered_file_set_rejects (m a : List File) (safe : File → Prop)
    (h : ¬m.Perm a) : verifyManifest m a safe = false := by
  classical
  have bad : ¬manifestValid m a safe := fun v => h v.2.2.1
  simp [verifyManifest, bad]

theorem duplicate_manifest_paths_reject (m a : List File) (safe : File → Prop)
    (h : ¬(m.map File.path).Nodup) : verifyManifest m a safe = false := by
  classical
  have bad : ¬manifestValid m a safe := fun v => h v.2.1
  simp [verifyManifest, bad]

structure PackageIdentity where
  tag : Nat
  host : Host
  platform : Platform
  versions : Versions
  deriving DecidableEq, Repr

structure DownloadFacts where
  transferComplete : Bool
  outerDigestMatches : Bool
  safeMembers : Bool
  packageEntryPresent : Bool
  actualIdentity : PackageIdentity
  deriving DecidableEq, Repr

def mayDelegate (expected : PackageIdentity) (f : DownloadFacts) : Bool :=
  f.transferComplete && f.outerDigestMatches && f.safeMembers && f.packageEntryPresent &&
    decide (f.actualIdentity = expected)

def delegate (expected : PackageIdentity) (f : DownloadFacts)
    (argv : List String) (downstreamExit : Nat) : Option (List String × Nat) :=
  if mayDelegate expected f then some (argv, downstreamExit) else none

theorem delegation_preserves_arguments_and_exit (expected : PackageIdentity)
    (f : DownloadFacts) (args : List String) (code : Nat)
    (h : mayDelegate expected f = true) : delegate expected f args code = some (args, code) := by
  simp [delegate, h]

theorem delegation_requires_all_integrity_facts (expected : PackageIdentity)
    (f : DownloadFacts) (args : List String) (code : Nat)
    (h : delegate expected f args code ≠ none) :
    f.transferComplete = true ∧ f.outerDigestMatches = true ∧ f.safeMembers = true ∧
      f.packageEntryPresent = true ∧ f.actualIdentity = expected := by
  simpa [delegate, mayDelegate, Bool.and_eq_true, and_assoc] using h

theorem wrong_release_host_or_platform_rejects (expected : PackageIdentity)
    (f : DownloadFacts) (args : List String) (code : Nat)
    (h : f.actualIdentity ≠ expected) : delegate expected f args code = none := by
  simp [delegate, mayDelegate, h]

inductive Kind where
  | source | package | downloader
  deriving DecidableEq, Repr

structure CoreFacts where
  sourceSafe : Bool
  nativeBinariesReady : Bool
  packageVerified : Bool
  packageHostPlatformMatches : Bool
  deriving DecidableEq, Repr

def coreReady (kind : Kind) (f : CoreFacts) : Bool :=
  f.sourceSafe && f.nativeBinariesReady &&
    match kind with
    | .source => true
    | .package => f.packageVerified && f.packageHostPlatformMatches
    | .downloader => false

theorem source_does_not_depend_on_released_package (f : CoreFacts) :
    coreReady .source f = (f.sourceSafe && f.nativeBinariesReady) := by simp [coreReady]

theorem package_requires_verified_matching_package (f : CoreFacts)
    (h : coreReady .package f = true) :
    f.packageVerified = true ∧ f.packageHostPlatformMatches = true := by
  simp only [coreReady, Bool.and_eq_true] at h
  exact h.2

theorem downloader_does_not_run_install_core (f : CoreFacts) :
    coreReady .downloader f = false := by simp [coreReady]

-- Admission unifies the source/package boundary, target ownership and resolved
-- Global authorization before a mutable transaction can begin.
structure Admission where
  kind : Kind
  core : CoreFacts
  target : Ownership.Target
  globalAction : Ownership.Action
  optionsValid : Bool
  recoveryHandled : Bool
  deriving DecidableEq, Repr

def admissionAllowed (a : Admission) : Bool :=
  coreReady a.kind a.core && Ownership.admissible a.target && a.optionsValid &&
    a.recoveryHandled && decide (a.globalAction ∈
      [Ownership.Action.skip, .install, .unchanged, .replace])

theorem unsafe_target_cannot_begin (a : Admission)
    (bad : Ownership.admissible a.target = false) : admissionAllowed a = false := by
  simp [admissionAllowed, bad]

theorem unresolved_authorization_cannot_begin (a : Admission)
    (bad : a.globalAction = .reject ∨ a.globalAction = .confirm) : admissionAllowed a = false := by
  rcases bad with h | h <;> simp [admissionAllowed, h]

theorem unknown_global_does_not_block_an_admissible_install (a : Admission)
    (ready : coreReady a.kind a.core = true) (target : Ownership.admissible a.target = true)
    (options : a.optionsValid = true) (recovery : a.recoveryHandled = true)
    (global : a.globalAction = Ownership.globalPlan true false .unknownDifferent) :
    admissionAllowed a = true := by
  simp [admissionAllowed, ready, target, options, recovery, global, Ownership.unknown_global_is_skipped_noninteractively]

theorem pending_unhandled_recovery_cannot_begin (a : Admission)
    (bad : a.recoveryHandled = false) : admissionAllowed a = false := by simp [admissionAllowed, bad]

inductive Action where
  | help | dryRun | install
  deriving DecidableEq, Repr

def optionFor (name : String) : Option Contract.OptionRow :=
  Contract.options.find? (fun row => row.name == name)

theorem help_alias_has_same_action_and_arity :
    (optionFor "-h").map (fun row => (row.canonical, row.arity)) = some ("--help", 0) ∧
    (optionFor "--help").map (fun row => (row.canonical, row.arity)) = some ("--help", 0) := by decide

theorem removed_install_dir_is_rejected : optionFor "--install-dir" = none := by decide

inductive Decision where
  | help | reject | preview | recoverThenInspect | inspect
  deriving DecidableEq, Repr

def choose (validOptions currentPending legacyPending : Bool) (action : Action) : Decision :=
  if !validOptions then .reject else
    match action with
    | .help => .help
    | .dryRun => if currentPending || legacyPending then .reject else .preview
    | .install =>
      if legacyPending then .reject
      else if currentPending then .recoverThenInspect else .inspect

def readonly {State : Type} (state : State) (valid current legacy : Bool) (action : Action) :
    State × Decision := (state, choose valid current legacy action)

theorem help_does_not_recover (current legacy : Bool) : choose true current legacy .help = .help := rfl

theorem pending_dry_run_rejects (current legacy : Bool) (pending : current || legacy) :
    choose true current legacy .dryRun = .reject := by
  simp [choose, pending]

theorem two_pending_transactions_reject : choose true true true .install = .reject := rfl

theorem current_pending_transaction_recovers_first :
    choose true true false .install = .recoverThenInspect := rfl

theorem legacy_pending_transaction_rejects (current : Bool) :
    choose true current true .install = .reject := by cases current <;> rfl

theorem invalid_options_reject (current legacy : Bool) (a : Action) :
    choose false current legacy a = .reject := rfl

theorem readonly_preserves_formal_targets {State : Type} (s : State)
    (valid current legacy : Bool) (a : Action) :
    (readonly s valid current legacy a).1 = s := rfl

inductive Effect where
  | download | delegatePackage
  deriving DecidableEq, Repr

-- An abstract boundary trace, not an HTTP implementation. Downloader Dry Run
-- may download and delegate to Package's read-only preview; Help never does.
def downloaderRun (action : Action) (nativePlatformMatches : Bool)
    (expected : PackageIdentity) (f : DownloadFacts) (args : List String) (code : Nat) :
    List Effect × Option (List String × Nat) :=
  if action = .help ∨ nativePlatformMatches = false then ([], none)
  else match delegate expected f args code with
    | none => ([.download], none)
    | some result => ([.download, .delegatePackage], some result)

theorem help_has_no_download_or_delegation (platform : Bool) (expected : PackageIdentity)
    (f : DownloadFacts) (args : List String) (code : Nat) :
    downloaderRun .help platform expected f args code = ([], none) := by simp [downloaderRun]

theorem unsupported_native_platform_rejects_before_download (action : Action)
    (expected : PackageIdentity) (f : DownloadFacts) (args : List String) (code : Nat) :
    downloaderRun action false expected f args code = ([], none) := by simp [downloaderRun]

theorem failed_download_cannot_delegate (action : Action) (platform : Bool)
    (expected : PackageIdentity) (f : DownloadFacts) (args : List String) (code : Nat)
    (h : f.transferComplete = false) :
    (downloaderRun action platform expected f args code).2 = none := by
  simp [downloaderRun, delegate, mayDelegate, h, apply_ite]

structure ExitContext where
  interactive : Bool
  inputAvailable : Bool
  ci : Bool
  nested : Bool
  transactionSettled : Bool
  cleanupSettled : Bool
  lockReleased : Bool
  deriving DecidableEq, Repr

-- Settled means the required handling/cleanup attempt has returned, including
-- a documented safe warning. It does not assume every cleanup IO succeeded.
def finish (e : ExitContext) (code : Nat) : Option (Nat × Nat) :=
  if e.transactionSettled && e.cleanupSettled && e.lockReleased then
    some (code, if e.interactive && e.inputAvailable && !e.ci && !e.nested then 1 else 0)
  else none

theorem final_exit_preserves_result (e : ExitContext) (code result pauses : Nat)
    (h : finish e code = some (result, pauses)) : result = code := by
  unfold finish at h
  split at h
  · cases h
    rfl
  · contradiction

theorem final_pause_happens_at_most_once (e : ExitContext) (code result pauses : Nat)
    (h : finish e code = some (result, pauses)) : pauses ≤ 1 := by
  unfold finish at h
  split at h
  · split at h <;> cases h <;> decide
  · contradiction

theorem unfinished_cleanup_or_lock_prevents_final_pause (e : ExitContext) (code : Nat)
    (h : e.cleanupSettled = false ∨ e.lockReleased = false) : finish e code = none := by
  rcases h with h | h <;> simp [finish, h]

theorem nested_entry_never_pauses (e : ExitContext) (code : Nat)
    (h : e.nested = true) :
    finish e code = if e.transactionSettled && e.cleanupSettled && e.lockReleased
      then some (code, 0) else none := by simp [finish, h]

theorem noninteractive_ci_or_redirected_input_never_pauses (e : ExitContext) (code : Nat)
    (h : e.interactive = false ∨ e.ci = true ∨ e.inputAvailable = false) :
    finish e code = if e.transactionSettled && e.cleanupSettled && e.lockReleased
      then some (code, 0) else none := by
  rcases h with h | h | h <;> simp [finish, h]

theorem interactive_success_failure_cancel_and_preview_can_finish (code : Nat) :
    finish ⟨true, true, false, false, true, true, true⟩ code = some (code, 1) := rfl

end AgentWorkKit.Installer.Entry
