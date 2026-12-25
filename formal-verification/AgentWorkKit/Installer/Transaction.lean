module

public import AgentWorkKit.Installer.State
public import AgentWorkKit.Installer.Lock
public import Cslib.Foundations.Relation.Preserves

@[expose] public section

namespace AgentWorkKit.Installer.Transaction

open Identity

-- os-scripts/{mac,windows}/installer/install/install-core and transaction/transaction; Native failure/crash
-- stage loops, changed-source after-commit witness, E2E recovery scenarios.
-- A token represents one resource's content. One directory participant can
-- replace several resource tokens. State.Consistent separately checks its
-- actual per-file observation.
-- Prepare may create empty directories/scratch; actual means formal CONTENT,
-- not directory metadata. No cross-device rename or universal IO success assumed.
abbrev Snapshot := Component → Option Nat

def replaceParticipant (part : Participant) (actual desired : Snapshot) : Snapshot :=
  fun c => if participantOf c = part then desired c else actual c

theorem replacement_preserves_other_participants (part : Participant)
    (actual desired : Snapshot) (c : Component) (unrelated : participantOf c ≠ part) :
    replaceParticipant part actual desired c = actual c := by
  simp [replaceParticipant, unrelated]

inductive Phase where
  | initial | preflight | prepared | applying | verified | committed | published
  deriving DecidableEq, Repr

inductive Outcome where
  | running | failed | interrupted | success | warning
  deriving DecidableEq, Repr

structure Machine where
  phase : Phase
  actual : Snapshot
  journal : Bool
  verified : Bool
  committed : Bool
  published : Bool
  outcome : Outcome
  authority : Option State.Record
  applied : List Participant

def initial (old : Snapshot) (authority : Option State.Record) : Machine :=
  ⟨.initial, old, false, false, false, false, .running, authority, []⟩

def agrees (g : Bool) (actual desired : Snapshot) : Prop :=
  ∀ c ∈ required g, actual c = desired c

-- Reads/observations include runnable binaries and optional Global checks,
-- not merely the fact that Apply returned. Exceptions are explicit edges.
inductive Step (g : Bool) (desired : Snapshot) (record : State.Record)
    (observe : Snapshot → State.Observation) (classify : Nat → Component)
    (locked : Bool) : Machine → Machine → Prop where
  | preflight (s : Machine) (lock : locked = true) (run : s.outcome = .running)
      (phase : s.phase = .initial) (admission : Entry.Admission)
      (authorized : Entry.admissionAllowed admission = true)
      (managed : record.globalEnabled = Ownership.managed admission.globalAction)
      (copy : g = Ownership.needsCopy admission.globalAction) :
      Step g desired record observe classify locked s {s with phase := .preflight}
  | prepare (s : Machine) (lock : locked = true) (run : s.outcome = .running)
      (phase : s.phase = .preflight) :
      Step g desired record observe classify locked s {s with phase := .prepared, journal := true}
  | apply (s : Machine) (c : Participant) (lock : locked = true)
      (run : s.outcome = .running) (phase : s.phase = .prepared ∨ s.phase = .applying)
      (participant : c ∈ participants g) (next : ((participants g).drop s.applied.length).head? = some c)
      (saved : s.journal = true) :
      Step g desired record observe classify locked s
        {s with phase := .applying, actual := replaceParticipant c s.actual desired, applied := s.applied ++ [c]}
  | displace (s : Machine) (c : Participant) (lock : locked = true)
      (run : s.outcome = .running) (phase : s.phase = .prepared ∨ s.phase = .applying)
      (directory : c ∈ [Participant.root, .hostWork, .hostTooling])
      (next : ((participants g).drop s.applied.length).head? = some c)
      (saved : s.journal = true) :
      Step g desired record observe classify locked s
        {s with phase := .applying, actual := replaceParticipant c s.actual (fun _ => none)}
  | verify (s : Machine) (lock : locked = true) (run : s.outcome = .running)
      (phase : s.phase = .applying) (ordered : s.applied = participants g)
      (actual : agrees record.globalEnabled s.actual desired)
      (present : ∀ c ∈ required record.globalEnabled, desired c ≠ none)
      (configuration : g = true → record.globalEnabled = true) (nativeChecks : Bool)
      (checked : nativeChecks = true) :
      Step g desired record observe classify locked s {s with phase := .verified, verified := true}
  | commit (s : Machine) (lock : locked = true) (run : s.outcome = .running)
      (phase : s.phase = .verified) (checked : s.verified = true) :
      Step g desired record observe classify locked s {s with phase := .committed, committed := true}
  | publish (s : Machine) (lock : locked = true) (run : s.outcome = .running)
      (phase : s.phase = .committed) (commit : s.committed = true)
      (checked : State.Consistent record (observe s.actual) classify)
      (rechecked : agrees record.globalEnabled s.actual desired) :
      Step g desired record observe classify locked s
        {s with phase := .published, published := true, authority := some record}
  | cleanup (s : Machine) (lock : locked = true) (run : s.outcome = .running)
      (phase : s.phase = .published) (published : s.published = true) :
      Step g desired record observe classify locked s {s with journal := false, outcome := .success}
  | cleanupWarning (s : Machine) (lock : locked = true) (run : s.outcome = .running)
      (phase : s.phase = .published) (published : s.published = true) (pending : s.journal = true) :
      Step g desired record observe classify locked s {s with outcome := .warning}
  | fail (s : Machine) (lock : locked = true) (run : s.outcome = .running) :
      Step g desired record observe classify locked s {s with outcome := .failed}
  | interrupt (s : Machine) (lock : locked = true) (run : s.outcome = .running) :
      Step g desired record observe classify locked s {s with outcome := .interrupted}

-- All phases/outcomes are tracked; these are derived across Step, not supplied
-- as a premise on every successful transaction. Fail/interrupt leave evidence.
def invariant (g : Bool) (old desired : Snapshot) (record : State.Record)
    (observe : Snapshot → State.Observation) (classify : Nat → Component) (s : Machine) : Prop :=
  ((s.phase = .initial ∨ s.phase = .preflight ∨ s.phase = .prepared) → s.actual = old) ∧
  ((s.phase = .prepared ∨ s.phase = .applying ∨ s.phase = .verified ∨
      s.phase = .committed) → s.journal = true) ∧
  (s.verified = true → agrees record.globalEnabled s.actual desired ∧ s.applied = participants g ∧
    (g = true → record.globalEnabled = true)) ∧
  (s.committed = true → s.verified = true) ∧
  (s.published = true → s.committed = true ∧ s.authority = some record ∧
    State.Consistent record (observe s.actual) classify) ∧
  ((s.outcome = .success ∨ s.outcome = .warning) → s.published = true) ∧
  (s.phase = .verified → s.verified = true) ∧
  (s.phase = .committed → s.committed = true) ∧
  (s.phase = .published → s.published = true) ∧
  (s.phase = .initial ∨ s.phase = .preflight ∨ s.phase = .prepared ∨ s.phase = .applying →
    s.verified = false ∧ s.committed = false ∧ s.published = false) ∧
  (s.outcome = .success → s.journal = false) ∧
  (s.outcome = .warning → s.journal = true)

theorem initial_is_valid (g : Bool) (old desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component) (a : Option State.Record) :
    invariant g old desired r observe c (initial old a) := by
  simp [invariant, initial]

theorem step_preserves_invariant (g : Bool) (old desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component) (locked : Bool)
    (s t : Machine) (step : Step g desired r observe c locked s t)
    (inv : invariant g old desired r observe c s) :
    invariant g old desired r observe c t := by
  cases step <;> simp_all [invariant, agrees]

-- Reuse CSLib's preservation theorem over Mathlib's reflexive/transitive
-- relation closure rather than inventing an execution/history induction API.
theorem legal_history_preserves_invariant (g : Bool) (old desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component) (locked : Bool)
    (s t : Machine) (history : Relation.ReflTransGen (Step g desired r observe c locked) s t)
    (inv : invariant g old desired r observe c s) :
    invariant g old desired r observe c t := by
  have preserved : Relation.Preserves (Step g desired r observe c locked)
      (invariant g old desired r observe c) := by
    intro a b h ha
    exact step_preserves_invariant g old desired r observe c locked a b h ha
  exact (Relation.preserves_reflTransGen_iff.mpr preserved) history inv

theorem no_lock_has_no_transition (g : Bool) (desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component) (s t : Machine) :
    ¬Step g desired r observe c false s t := by
  intro h
  cases h <;> contradiction

theorem no_lock_history_preserves_everything (g : Bool) (desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component) (s t : Machine)
    (h : Relation.ReflTransGen (Step g desired r observe c false) s t) : t = s := by
  induction h with
  | refl => rfl
  | tail _ edge _ => exact False.elim (no_lock_has_no_transition g desired r observe c _ _ edge)

theorem preflight_prepare_preserve_old_content (g : Bool) (old desired : Snapshot)
    (r : State.Record) (observe : Snapshot → State.Observation) (c : Nat → Component)
    (s : Machine) (inv : invariant g old desired r observe c s)
    (phase : s.phase = .initial ∨ s.phase = .preflight ∨ s.phase = .prepared) :
    s.actual = old := inv.1 phase

theorem commit_requires_all_participants_verified (g : Bool) (old desired : Snapshot)
    (r : State.Record) (observe : Snapshot → State.Observation) (c : Nat → Component)
    (s : Machine) (inv : invariant g old desired r observe c s)
    (commit : s.committed = true) : agrees r.globalEnabled s.actual desired :=
  (inv.2.2.1 (inv.2.2.2.1 commit)).1

theorem commit_requires_ordered_writes (g : Bool) (old desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component)
    (s : Machine) (inv : invariant g old desired r observe c s)
    (commit : s.committed = true) : s.applied = participants g :=
  (inv.2.2.1 (inv.2.2.2.1 commit)).2.1

theorem unchanged_global_is_checked_after_commit (old desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component)
    (s : Machine) (inv : invariant false old desired r observe c s)
    (managed : r.globalEnabled = true) (commit : s.committed = true) :
    s.actual .global = desired .global ∧ Participant.global ∉ s.applied := by
  have checked := commit_requires_all_participants_verified false old desired r observe c s inv commit
  rw [commit_requires_ordered_writes false old desired r observe c s inv commit]
  exact ⟨checked .global (by rw [managed]; decide), by decide⟩

theorem success_requires_publication_and_consistent_state (g : Bool) (old desired : Snapshot)
    (r : State.Record) (observe : Snapshot → State.Observation) (c : Nat → Component)
    (s : Machine) (inv : invariant g old desired r observe c s)
    (done : s.outcome = .success ∨ s.outcome = .warning) :
    s.committed = true ∧ s.authority = some r ∧ State.Consistent r (observe s.actual) c :=
  inv.2.2.2.2.1 (inv.2.2.2.2.2.1 done)

theorem uncommitted_cannot_be_success (g : Bool) (old desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component) (s : Machine)
    (inv : invariant g old desired r observe c s) (h : s.committed = false) :
    s.outcome ≠ .success ∧ s.outcome ≠ .warning := by
  constructor <;> intro done
  · have yes := (success_requires_publication_and_consistent_state g old desired r observe c s inv
      (Or.inl done)).1
    simp_all
  · have yes := (success_requires_publication_and_consistent_state g old desired r observe c s inv
      (Or.inr done)).1
    simp_all

theorem apply_preserves_other_participants (s : Machine) (desired : Snapshot)
    (part other : Component) (h : other ≠ part) :
    Function.update s.actual part (desired part) other = s.actual other :=
  Function.update_of_ne h _ _

theorem failure_or_interruption_preserves_recovery_evidence (s : Machine) :
    ({s with outcome := .failed} : Machine).actual = s.actual ∧
    ({s with outcome := .failed} : Machine).journal = s.journal ∧
    ({s with outcome := .interrupted} : Machine).actual = s.actual ∧
    ({s with outcome := .interrupted} : Machine).journal = s.journal := by
  exact ⟨rfl, rfl, rfl, rfl⟩

theorem before_commit_failure_keeps_journal (g : Bool) (old desired : Snapshot)
    (r : State.Record) (observe : Snapshot → State.Observation) (c : Nat → Component)
    (s : Machine) (inv : invariant g old desired r observe c s)
    (phase : s.phase = .prepared ∨ s.phase = .applying ∨ s.phase = .verified ∨ s.phase = .committed) :
    ({s with outcome := .failed} : Machine).journal = true := inv.2.1 phase

theorem cleanup_warning_preserves_committed_content_and_authority (s : Machine) :
    ({s with outcome := .warning} : Machine).actual = s.actual ∧
    ({s with outcome := .warning} : Machine).authority = s.authority ∧
    ({s with outcome := .warning} : Machine).journal = s.journal := ⟨rfl, rfl, rfl⟩

def phaseRank : Phase → Nat
  | .initial => 0 | .preflight => 1 | .prepared => 2 | .applying => 3
  | .verified => 4 | .committed => 5 | .published => 6

theorem stages_cannot_run_backwards (g : Bool) (desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component) (locked : Bool)
    (s t : Machine) (h : Step g desired r observe c locked s t) :
    phaseRank s.phase ≤ phaseRank t.phase := by
  cases h <;> simp_all [phaseRank] <;> grind [phaseRank]

def consumerObservation (observe : Snapshot → State.Observation) (s : Machine) : State.Observation :=
  {observe s.actual with pendingTransaction := s.journal}

theorem cleared_success_is_usable (g : Bool) (old desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component) (s : Machine)
    (inv : invariant g old desired r observe c s) (done : s.outcome = .success) :
    State.valid r (consumerObservation observe s) c := by
  have consistent := (success_requires_publication_and_consistent_state g old desired r observe c s inv
    (Or.inl done)).2.2
  have clear := inv.2.2.2.2.2.2.2.2.2.2.1 done
  exact ⟨⟨consistent.reader, consistent.schema, consistent.normalized, consistent.physical, consistent.entries, consistent.identity,
    consistent.versions, consistent.unique, consistent.actual, consistent.participants,
    consistent.language⟩, clear⟩

theorem cleanup_warning_is_not_yet_usable (g : Bool) (old desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (c : Nat → Component) (s : Machine)
    (inv : invariant g old desired r observe c s) (warning : s.outcome = .warning) :
    ¬State.valid r (consumerObservation observe s) c := by
  intro usable
  have pending := inv.2.2.2.2.2.2.2.2.2.2.2 warning
  have clear : s.journal = false := usable.2
  simp_all

-- Construct a full participant-by-participant legal history; witnesses do
-- not assume the commit/success conclusion, or collapse the phases together.
def applyParts (desired : Snapshot) (s : Machine) : List Participant → Machine
  | [] => s
  | c :: rest => applyParts desired
      {s with phase := .applying, actual := replaceParticipant c s.actual desired, applied := s.applied ++ [c]} rest

theorem apply_parts_preserves_running (desired : Snapshot) (s : Machine) (parts : List Participant) :
    (applyParts desired s parts).outcome = s.outcome := by
  induction parts generalizing s with
  | nil => rfl
  | cons part rest ih => exact ih _

theorem apply_parts_preserves_journal (desired : Snapshot) (s : Machine) (parts : List Participant) :
    (applyParts desired s parts).journal = s.journal := by
  induction parts generalizing s with
  | nil => rfl
  | cons part rest ih => exact ih _

theorem apply_parts_history (g : Bool) (desired : Snapshot) (r : State.Record)
    (observe : Snapshot → State.Observation) (classify : Nat → Component)
    (parts : List Participant) (s : Machine)
    (ordered : s.applied ++ parts = participants g) (run : s.outcome = .running)
    (phase : s.phase = .prepared ∨ s.phase = .applying) (saved : s.journal = true) :
    Relation.ReflTransGen (Step g desired r observe classify true) s (applyParts desired s parts) := by
  induction parts generalizing s with
  | nil => exact .refl
  | cons part rest ih =>
    have member : part ∈ participants g := by rw [← ordered]; simp
    have next : ((participants g).drop s.applied.length).head? = some part := by
      rw [← ordered]
      simp
    exact .head (.apply s part rfl run phase member next saved)
      (ih _ (by simpa using ordered) run (Or.inr rfl) saved)

theorem apply_parts_order (desired : Snapshot) (s : Machine) (parts : List Participant) :
    (applyParts desired s parts).applied = s.applied ++ parts := by
  induction parts generalizing s with
  | nil => simp [applyParts]
  | cons part rest ih => simp [applyParts, ih]

theorem applying_all_required_matches_desired (g : Bool) (desired : Snapshot) (s : Machine) :
    agrees g (applyParts desired s (participants g)).actual desired := by
  intro c hc
  cases g <;> cases c <;> simp_all [required_exact, participants_exact, applyParts, replaceParticipant, participantOf, Contract.resources]

theorem applying_required_enters_apply_phase (g : Bool) (desired : Snapshot) (s : Machine) :
    (applyParts desired s (participants g)).phase = .applying := by
  cases g <;> rfl

theorem legal_first_install_and_reinstall_paths (g : Bool) (old desired : Snapshot)
    (authority : Option State.Record) (r : State.Record)
    (observe : Snapshot → State.Observation) (classify : Nat → Component)
    (admission : Entry.Admission) (authorized : Entry.admissionAllowed admission = true)
    (present : ∀ c ∈ required r.globalEnabled, desired c ≠ none)
    (unchanged : r.globalEnabled = true → g = false → old .global = desired .global)
    (managed : r.globalEnabled = Ownership.managed admission.globalAction)
    (copy : g = Ownership.needsCopy admission.globalAction)
    (publication : State.Consistent r
      (observe (applyParts desired
        {initial old authority with phase := .prepared, journal := true} (participants g)).actual)
      classify) :
    ∃ final, Relation.ReflTransGen (Step g desired r observe classify true)
      (initial old authority) final ∧ final.outcome = .success ∧
      agrees r.globalEnabled final.actual desired ∧ final.authority = some r := by
  let pf : Machine := {initial old authority with phase := .preflight}
  let prepared : Machine := {pf with phase := .prepared, journal := true}
  let applied := applyParts desired prepared (participants g)
  let verified : Machine := {applied with phase := .verified, verified := true}
  let committed : Machine := {verified with phase := .committed, committed := true}
  let published : Machine :=
    {committed with phase := .published, published := true, authority := some r}
  let final : Machine := {published with journal := false, outcome := .success}
  have run : applied.outcome = .running := apply_parts_preserves_running desired prepared (participants g)
  have phase : applied.phase = .applying := applying_required_enters_apply_phase g desired prepared
  have actual : agrees r.globalEnabled applied.actual desired := by
    intro c hc
    by_cases writes : c ∈ required g
    · exact applying_all_required_matches_desired g desired prepared c writes
    · have isGlobal : c = .global := by
        by_contra core
        exact writes (core_coverage_independent_of_global g g c core).2
      subst c
      have enabled := (global_participates_exactly_when_enabled _).mp hc
      have noCopy : g = false := by cases g <;> simp_all [required_exact]
      simpa [applied, noCopy, prepared, pf, initial, participants_exact, applyParts, replaceParticipant,
        participantOf, Contract.resources] using unchanged enabled noCopy
  have preflight : Step g desired r observe classify true (initial old authority) pf :=
    .preflight _ rfl rfl rfl admission authorized managed copy
  have prepare : Step g desired r observe classify true pf prepared := .prepare _ rfl rfl rfl
  have applyAll := apply_parts_history g desired r observe classify (participants g) prepared
    rfl rfl (Or.inl rfl) rfl
  have verify : Step g desired r observe classify true applied verified :=
    .verify _ rfl run phase (by simp [applied, apply_parts_order, prepared, pf, initial])
      actual present (by rw [copy, managed]; exact Ownership.copy_implies_managed _) true rfl
  have commit : Step g desired r observe classify true verified committed :=
    .commit _ rfl run rfl rfl
  have publish : Step g desired r observe classify true committed published :=
    .publish _ rfl run rfl rfl publication actual
  have cleanup : Step g desired r observe classify true published final :=
    .cleanup _ rfl run rfl rfl
  exact ⟨final, (Relation.ReflTransGen.single preflight).trans ((Relation.ReflTransGen.single prepare).trans
    (applyAll.trans ((Relation.ReflTransGen.single verify).trans ((Relation.ReflTransGen.single commit).trans
      ((Relation.ReflTransGen.single publish).trans (Relation.ReflTransGen.single cleanup)))))), rfl, actual, rfl⟩

theorem publication_requires_postcommit_verification (g : Bool) (desired : Snapshot)
    (r : State.Record) (observe : Snapshot → State.Observation) (c : Nat → Component)
    (s t : Machine) (edge : Step g desired r observe c true s t)
    (before : s.published = false) (after : t.published = true) :
    agrees r.globalEnabled s.actual desired := by
  cases edge <;> simp_all

theorem fail_and_interrupt_are_reachable (g : Bool) (old desired : Snapshot)
    (authority : Option State.Record) (r : State.Record)
    (observe : Snapshot → State.Observation) (classify : Nat → Component) :
    Step g desired r observe classify true (initial old authority)
      {initial old authority with outcome := .failed} ∧
    Step g desired r observe classify true (initial old authority)
      {initial old authority with outcome := .interrupted} :=
  ⟨.fail _ rfl rfl, .interrupt _ rfl rfl⟩

end AgentWorkKit.Installer.Transaction
