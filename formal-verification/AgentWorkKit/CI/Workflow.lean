module

public import AgentWorkKit.CI.Rust
public import AgentWorkKit.CI.Scenarios
public import Cslib.Foundations.Relation.Preserves
public import Mathlib.Logic.Function.Basic

@[expose] public section

namespace AgentWorkKit.CI.Workflow

-- .github/workflows/{validation,cli-validation,build-and-validate-packages}.yml;
-- test_branch_validation: base_dependency_chain_and_fail_closed_confirm,
-- adjacent_outputs_never_read_transitive_needs, entrypoints_call_exactly_one_shared_validation_layer.
-- Platform branches represent the reusable workflows' parallel native jobs.
inductive Stage
  | preflight | cli (platform : Platform) | package (platform : Platform)
  | checksum (platform : Platform) | strict | confirm
  deriving DecidableEq, Repr

def rank : Stage → Nat
  | .preflight => 0 | .cli _ => 1 | .package _ => 2
  | .checksum _ => 3 | .strict => 4 | .confirm => 5

def needs : Stage → List Stage
  | .preflight => []
  | .cli _ => [.preflight]
  | .package _ => [.cli .macos, .cli .windows]
  | .checksum p => [.package p]
  | .strict => [.checksum .macos, .checksum .windows]
  | .confirm => [.strict]

def edge (a b : Stage) : Prop := a ∈ needs b

theorem dependencies_are_adjacent_and_acyclic {a b : Stage} (h : edge a b) :
    rank a + 1 = rank b := by
  cases b <;> simp_all [edge, needs, rank] <;> rcases h with rfl | rfl <;> rfl

theorem no_self_dependency (s : Stage) : ¬ edge s s := by
  intro h
  have := dependencies_are_adjacent_and_acyclic h
  omega

theorem same_stage_branches_have_no_dependency {a b : Stage} (h : rank a = rank b) :
    ¬ edge a b := by
  intro e
  have := dependencies_are_adjacent_and_acyclic e
  omega

theorem dependency_path_strictly_increases_rank {a b : Stage}
    (h : Relation.TransGen edge a b) : rank a < rank b := by
  induction h with
  | single e => have := dependencies_are_adjacent_and_acyclic e; omega
  | tail _ e ih => have := dependencies_are_adjacent_and_acyclic e; omega

theorem dependency_cycle_impossible (s : Stage) : ¬ Relation.TransGen edge s s := by
  intro cycle
  have := dependency_path_strictly_increases_rank cycle
  omega

-- Real GitHub job scheduling and always()/success semantics are external facts.
-- This policy expresses their required contract, rather than claiming YAML refinement.
def scheduled (result : Stage → Outcome) : Prop :=
  ∀ s, result s = .passed → ∀ prerequisite ∈ needs s, result prerequisite = .passed

-- Abstract completion, not a CI executor: a stage completes once; passing requires
-- its adjacent prerequisites. Runner retries are distinct attempts, not rewrites
-- of a previously passed stage in this history.
inductive Completion : (Stage → Outcome) → (Stage → Outcome) → Prop
  | finish (r : Stage → Outcome) (s : Stage) (o : Outcome)
      (pending : r s = .unavailable)
      (prerequisites : o = .passed → ∀ p ∈ needs s, r p = .passed) :
      Completion r (Function.update r s o)

theorem completion_preserves_dependencies {before after : Stage → Outcome}
    (step : Completion before after) (valid : scheduled before) : scheduled after := by
  cases step with
  | finish s o pending prerequisites =>
    intro current passed p member
    by_cases same : current = s
    · subst current
      have ho : o = .passed := by simpa using passed
      have hp := prerequisites ho p member
      have different : p ≠ s := by intro eq; subst p; rw [pending] at hp; contradiction
      simpa [Function.update_of_ne different] using hp
    · have hc : before current = .passed := by simpa [Function.update_of_ne same] using passed
      have hp := valid current hc p member
      have different : p ≠ s := by intro eq; subst p; rw [pending] at hp; contradiction
      simpa [Function.update_of_ne different] using hp

theorem completion_history_preserves_dependencies {before after : Stage → Outcome}
    (history : Relation.ReflTransGen Completion before after) (valid : scheduled before) :
    scheduled after := by
  have preserved : Relation.Preserves Completion scheduled :=
    fun _ _ step => completion_preserves_dependencies step
  exact (Relation.preserves_reflTransGen_iff.mpr preserved) history valid

theorem initial_results_are_scheduled : scheduled (fun _ => .unavailable) := by
  simp [scheduled]

theorem passing_confirm_requires_entire_base {r : Stage → Outcome} (policy : scheduled r)
    (confirm : r .confirm = .passed) : ∀ s, r s = .passed := by
  have strict := policy .confirm confirm .strict (by simp [needs])
  have checksum : ∀ p, r (.checksum p) = .passed := by
    intro p; apply policy .strict strict; cases p <;> simp [needs]
  have package : ∀ p, r (.package p) = .passed := by
    intro p; exact policy (.checksum p) (checksum p) (.package p) (by simp [needs])
  have cli : ∀ p, r (.cli p) = .passed := by
    intro p; apply policy (.package .macos) (package .macos); cases p <;> simp [needs]
  have preflight := policy (.cli .macos) (cli .macos) .preflight (by simp [needs])
  intro s
  cases s with
  | preflight => exact preflight
  | cli p => exact cli p
  | package p => exact package p
  | checksum p => exact checksum p
  | strict => exact strict
  | confirm => exact confirm

theorem necessary_failure_skip_cancel_or_missing_blocks_confirm {r : Stage → Outcome}
    (policy : scheduled r) {s : Stage} (bad : r s ≠ .passed) : r .confirm ≠ .passed :=
  fun h => bad (passing_confirm_requires_entire_base policy h s)

-- The token leanResult is the actual external build result, not a proposition
-- manufactured by the specification. Integration into the sole Preflight belongs
-- to the workflow integration work; no additional job or parallel gate is defined.
structure Evidence where
  rust : Platform → Rust.Report
  binaries : Platform → Binary
  packages : Platform → Host → Package
  installed : Platform → Host → Installed
  simulations : Platform → Scenarios.Mode → Scenarios.Simulation
  nativeExit : Platform → Nat
  nativeOrigin : Platform → Origin
  recovery : Platform → List RecoveryResult
  phaseOutcome : Platform → Host → Fin 3 → Outcome
  phaseOrigin : Platform → Host → Fin 3 → Origin
  leanResult : Outcome

structure Accepted (c : Context) (target : Platform → Nat) (hash : Finset Nat → Nat)
    (required : Scenarios.Requirements) (results : Stage → Outcome) (e : Evidence) : Prop where
  scheduling : scheduled results
  confirm : results .confirm = .passed
  lean : e.leanResult = .passed
  rust : ∀ p, Rust.Valid hash c target (e.rust p)
  platforms : ∀ p, (e.rust p).origin.platform = p
  matchingRust : Rust.consistent (e.rust .macos) (e.rust .windows)
  chains : ∀ p h, Chain c target (e.binaries p) (e.packages p h) (e.installed p h)
  hosts : ∀ p h, (e.packages p h).host = h
  packageProducer : ∀ p h, (e.packages p h).origin = e.nativeOrigin p
  reportProducer : ∀ p, (e.rust p).origin = (e.binaries p).origin
  scenarios : ∀ p mode, Scenarios.complete required (e.simulations p mode)
  scenarioScope : ∀ p mode, (e.simulations p mode).mode = mode
  native : ∀ p, nativeAccepted (e.nativeExit p) (e.recovery p)
  phases : ∀ p h phase, e.phaseOutcome p h phase = .passed
  phaseProducer : ∀ p h phase, e.phaseOrigin p h phase = (e.packages p h).origin

-- Absence/read failure yields no bundle; typed evidence is only supplied after
-- actual parsers obtained every required record. No synthetic zero/success fills it.
def gate (c : Context) (t : Platform → Nat) (hash : Finset Nat → Nat)
    (required : Scenarios.Requirements) (results : Stage → Outcome)
    (inputs : Option Evidence) : Prop :=
  ∃ e, inputs = some e ∧ Accepted c t hash required results e

theorem missing_evidence_bundle_rejected (c : Context) (t : Platform → Nat)
    (hash : Finset Nat → Nat) (required : Scenarios.Requirements) (r : Stage → Outcome) :
    ¬ gate c t hash required r none := by simp [gate]

theorem external_lean_failure_blocks_gate {c : Context} {t : Platform → Nat}
    {hash : Finset Nat → Nat} {required : Scenarios.Requirements}
    {r : Stage → Outcome} {e : Evidence} (bad : e.leanResult ≠ .passed) :
    ¬ Accepted c t hash required r e := fun valid => bad valid.lean

theorem any_package_phase_failure_blocks_gate {c : Context} {t : Platform → Nat}
    {hash : Finset Nat → Nat} {required : Scenarios.Requirements}
    {r : Stage → Outcome} {e : Evidence} {p : Platform} {h : Host} {phase : Fin 3}
    (bad : e.phaseOutcome p h phase ≠ .passed) : ¬ Accepted c t hash required r e :=
  fun valid => bad (valid.phases p h phase)

theorem accepted_has_complete_base {c : Context} {t : Platform → Nat}
    {hash : Finset Nat → Nat} {required : Scenarios.Requirements}
    {r : Stage → Outcome} {e : Evidence} (h : Accepted c t hash required r e) :
    ∀ s, r s = .passed := passing_confirm_requires_entire_base h.scheduling h.confirm

theorem accepted_rejects_cross_platform_difference {c : Context} {t : Platform → Nat}
    {hash : Finset Nat → Nat} {required : Scenarios.Requirements}
    {r : Stage → Outcome} {e : Evidence}
    (bad : ¬ Rust.consistent (e.rust .macos) (e.rust .windows)) :
    ¬ Accepted c t hash required r e := fun valid => bad valid.matchingRust

theorem wrong_platform_slot_rejected {c : Context} {t : Platform → Nat}
    {hash : Finset Nat → Nat} {required : Scenarios.Requirements}
    {r : Stage → Outcome} {e : Evidence} {p : Platform}
    (bad : (e.rust p).origin.platform ≠ p) : ¬ Accepted c t hash required r e :=
  fun valid => bad (valid.platforms p)

theorem wrong_native_or_phase_attempt_rejected {c : Context} {t : Platform → Nat}
    {hash : Finset Nat → Nat} {required : Scenarios.Requirements}
    {r : Stage → Outcome} {e : Evidence} {p : Platform} {h : Host} {phase : Fin 3}
    (bad : e.nativeOrigin p ≠ (e.packages p h).origin ∨
      e.phaseOrigin p h phase ≠ (e.packages p h).origin) : ¬ Accepted c t hash required r e := by
  intro valid
  rcases bad with bad | bad
  · exact bad (valid.packageProducer p h).symm
  · exact bad (valid.phaseProducer p h phase)

-- All enclosing entrypoints call one immediate reusable layer. Recursive expansion
-- has a single base leaf, so Preflight's count remains one for Publish as well.
inductive Entry | branch | pr | publish deriving DecidableEq, Repr
inductive Layer | base | candidate deriving DecidableEq, Repr

def directLayer : Entry → Layer
  | .branch => .base | .pr => .candidate | .publish => .candidate

def baseInvocations : Layer → List Unit
  | .base => [()] | .candidate => baseInvocations .base
termination_by layer => match layer with | .base => 0 | .candidate => 1

theorem one_preflight_per_run (entry : Entry) :
    (baseInvocations (directLayer entry)).length = 1 := by
  cases entry <;> simp [directLayer, baseInvocations]

-- Concurrency scopes are disjoint tagged values, not concatenated untrusted text.
inductive Group | branch (ref : Nat) | pr (number : Nat) | credentials (number : Nat)
  | publish (ref : Nat) deriving DecidableEq, Repr

def cancelsPrevious : Group → Bool | .publish _ => false | _ => true

theorem separate_workflows_never_share_group (n : Nat) :
    Group.pr n ≠ .credentials n ∧ Group.branch n ≠ .publish n := by simp

theorem publish_does_not_cancel_in_progress (ref : Nat) :
    cancelsPrevious (.publish ref) = false := rfl

-- Outputs travel unchanged through the adjacent stage only.
def forward {α : Type} (output : α) : α := output

theorem adjacent_forwarding_preserves_identity {α : Type} (identity : α) :
    forward (forward (forward identity)) = identity := rfl

end AgentWorkKit.CI.Workflow
