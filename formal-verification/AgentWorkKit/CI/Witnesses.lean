module

public import AgentWorkKit.CI.Workflow
public import AgentWorkKit.CI.Summary
public import Mathlib.Data.Finset.Card

@[expose] public section

namespace AgentWorkKit.CI.Witnesses

-- Small synthetic witnesses exercise the independent records and full gate.
-- They are not a permanent test/scenario registry or claims about actual runners.
def context : Context := ⟨1, 2, 3, 2⟩
def target : Platform → Nat | .macos => 10 | .windows => 20
def origin (p : Platform) (a : Nat) : Origin := ⟨1, 2, 3, p, a⟩
def digests : Digests := ⟨40, 50⟩
def binary (p : Platform) : Binary := ⟨origin p 1, target p, 3, digests, true, true, .passed⟩
def package (p : Platform) (h : Host) : Package :=
  ⟨origin p 2, origin p 1, h, target p, 6, 7, 8, digests, true⟩
def installed (p : Platform) (h : Host) : Installed :=
  ⟨package p h, digests, digests, origin p 1, true, .passed⟩

def scope : Rust.Scope := ⟨true, true, true, true, true, true, true⟩
def report (p : Platform) : Rust.Report :=
  ⟨origin p 1, 3, target p, [⟨1, .passed⟩], 1, 1, 0, 0, 1,
    some ⟨1, 0, 0⟩, scope, scope, .passed, .passed, .passed⟩

-- Deliberately non-injective synthetic digest: identity equality is still checked.
def hash (ids : Finset Nat) : Nat := ids.card
def required : Scenarios.Requirements := ⟨(fun mode => match mode with | .binary => {1} | .installed => {2}), {1, 2}⟩
def caseRecord (name : Nat) : Scenarios.Case := ⟨name, [1], [1], [1], true, .passed⟩
def simulation (mode : Scenarios.Mode) : Scenarios.Simulation :=
  ⟨mode, [caseRecord (match mode with | .binary => 1 | .installed => 2)],
    {1, 2}, 1, 1, [1], [1], true, true, true, 2⟩

def evidence : Workflow.Evidence :=
  ⟨report, binary, package, installed, fun _ => simulation, fun _ => 0, fun p => origin p 2,
    fun _ => [.noSeparateHomeVolume], fun _ _ _ => .passed, fun p _ _ => origin p 2, .passed⟩

theorem binary_to_installed_chain_reachable (p : Platform) (h : Host) :
    Chain context target (binary p) (package p h) (installed p h) := by
  constructor <;> simp [Binary.valid, Origin.inContext, sameSource, context, binary,
    package, installed, origin]

theorem complete_workspace_reachable (p : Platform) : Rust.Valid hash context target (report p) := by
  constructor <;> simp [Rust.identifiers, Rust.Scope.testComplete, Rust.Scope.docComplete,
    Origin.inContext, hash, context, origin, report, scope]

theorem both_scenario_scopes_reachable (mode : Scenarios.Mode) :
    Scenarios.complete required (simulation mode) := by
  cases mode <;> simp [Scenarios.complete, Scenarios.Case.valid, required, simulation, caseRecord]

theorem full_gate_success_is_reachable :
    Workflow.Accepted context target hash required (fun _ => .passed) evidence := by
  constructor
  · simp [Workflow.scheduled]
  · rfl
  · rfl
  · exact complete_workspace_reachable
  · intro p; rfl
  · simp [evidence, report, Rust.consistent, Rust.identifiers, Rust.outcomes]
  · exact binary_to_installed_chain_reachable
  · intro p h; rfl
  · intro p h; rfl
  · intro p; rfl
  · intro p mode; exact both_scenario_scopes_reachable mode
  · intro p mode; rfl
  · intro p; simp [evidence, nativeAccepted]
  · intro p h phase; rfl
  · intro p h phase; rfl

theorem all_nonpassing_external_lean_results_rejected (bad : Outcome) (h : bad ≠ .passed) :
    ¬ Workflow.Accepted context target hash required (fun _ => .passed)
      {evidence with leanResult := bad} := Workflow.external_lean_failure_blocks_gate h

theorem mismatched_host_reachable_and_rejected :
    ¬ Chain context target (binary .macos) (package .macos .codex)
      (installed .macos .claude) := by
  apply wrong_zip_or_host_rejected
  exact Or.inr (Or.inr (Or.inl (by decide)))

theorem equal_count_and_digest_do_not_hide_changed_identity :
    let wrong := {report .windows with tests := [⟨2, .passed⟩]}
    wrong.count = (report .macos).count ∧ wrong.digest = (report .macos).digest ∧
      ¬ Rust.consistent (report .macos) wrong := by
  simp [report, Rust.consistent, Rust.identifiers]

theorem cancelled_and_skipped_tests_are_rejected :
    ¬ Rust.Valid hash context target {report .macos with tests := [⟨1, .cancelled⟩]} ∧
    ¬ Rust.Valid hash context target {report .macos with tests := [⟨1, .skipped⟩]} := by
  constructor
  · exact Rust.any_nonpassing_test_rejected (test := ⟨1, .cancelled⟩) (by simp) (by decide)
  · exact Rust.any_nonpassing_test_rejected (test := ⟨1, .skipped⟩) (by simp) (by decide)

theorem installed_scope_cannot_replace_binary_scope :
    ¬ Scenarios.complete required {simulation .installed with mode := .binary} := by
  apply Scenarios.unexpected_scenario_rejected (c := caseRecord 2)
  · simp [simulation]
  · simp [caseRecord, required]

theorem valid_credentials_failure_is_reachable :
    let c : Summary.Credentials := ⟨3, 3, true, true, true, true, true, true, .failed⟩
    (Summary.credentialDocument c).map Summary.Document.terminal = some .failed := by
  apply Summary.credentials_failure_keeps_formal_result
  simp [Summary.Credentials.valid]

end AgentWorkKit.CI.Witnesses
