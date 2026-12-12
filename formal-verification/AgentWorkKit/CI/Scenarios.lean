module

public import AgentWorkKit.CI.Evidence

@[expose] public section

namespace AgentWorkKit.CI.Scenarios

-- host_simulation/evidence.py scenario_names / scenario_evidence; simulation.py
-- required_scenario_names; strict_validation_evidence.complete_host_simulation.
-- Required names are supplied from the checked executable definition, never from
-- the report's own list. AST resolution and actual CLI assertions remain Python tests.
inductive Mode | binary | installed deriving DecidableEq, Repr

-- Both sets come from current execution/validation definitions, not the report.
structure Requirements where
  scenarios : Mode → Finset Nat
  binaryFields : Finset Nat

structure Case where
  name : Nat
  turns : List Nat
  calls : List Nat
  assertions : List Nat
  callsWellFormed : Bool
  outcome : Outcome
  deriving DecidableEq, Repr

def Case.valid (c : Case) : Prop :=
  c.turns ≠ [] ∧ c.assertions ≠ [] ∧ c.callsWellFormed = true ∧ c.outcome = .passed

structure Simulation where
  mode : Mode
  cases : List Case
  -- Affirmatively satisfied binary-mode REQUIRED_EVIDENCE observations, not
  -- merely present JSON keys. Native readers check truth/type of each claim;
  -- positive Work/Skill counts and repair observations are separate below.
  binaryEvidence : Finset Nat
  workCalls : Nat
  skillCalls : Nat
  repairCalls : List Nat
  repairAssertions : List Nat
  repairPassed : Bool
  physicalEntries : Bool
  nonInstallCwd : Bool
  installedRuntime : Nat
  deriving DecidableEq

def complete (required : Requirements) (s : Simulation) : Prop :=
  (s.cases.map Case.name).Nodup ∧
    (s.cases.map Case.name).toFinset = required.scenarios s.mode ∧
    (∀ c ∈ s.cases, c.valid) ∧
    match s.mode with
    | .binary => required.binaryFields ⊆ s.binaryEvidence ∧ 0 < s.workCalls ∧ 0 < s.skillCalls ∧
        s.repairCalls ≠ [] ∧ s.repairAssertions ≠ [] ∧ s.repairPassed = true
    | .installed => s.physicalEntries = true ∧ s.nonInstallCwd = true ∧
        ∃ c ∈ s.cases, c.name = s.installedRuntime ∧ c.calls ≠ []

theorem complete_uses_external_required_set {required : Requirements}
    {s : Simulation} (h : complete required s) :
    ∀ name, name ∈ required.scenarios s.mode ↔ ∃ c ∈ s.cases, c.name = name := by
  intro name
  rw [← h.2.1]
  simp only [List.mem_toFinset, List.mem_map]

theorem missing_scenario_rejected {required : Requirements} {s : Simulation}
    {name : Nat} (hr : name ∈ required.scenarios s.mode)
    (missing : ∀ c ∈ s.cases, c.name ≠ name) : ¬ complete required s := by
  intro valid
  obtain ⟨c, hc, he⟩ := (complete_uses_external_required_set valid name).mp hr
  exact missing c hc he

theorem unexpected_scenario_rejected {required : Requirements} {s : Simulation}
    {c : Case} (hc : c ∈ s.cases) (extra : c.name ∉ required.scenarios s.mode) :
    ¬ complete required s := by
  intro valid
  exact extra ((complete_uses_external_required_set valid c.name).mpr ⟨c, hc, rfl⟩)

theorem empty_turns_assertions_or_failure_rejected {required : Requirements}
    {s : Simulation} {c : Case} (hc : c ∈ s.cases)
    (bad : c.turns = [] ∨ c.assertions = [] ∨ c.outcome ≠ .passed ∨
      c.callsWellFormed = false) : ¬ complete required s := by
  intro valid
  have := valid.2.2.1 c hc
  unfold Case.valid at this
  rcases bad with h | h | h | h <;> simp_all

theorem installed_requires_physical_entries_and_non_install_cwd
    {required : Requirements} {s : Simulation} (h : complete required s)
    (mode : s.mode = .installed) : s.physicalEntries = true ∧ s.nonInstallCwd = true := by
  have hs := h.2.2.2
  rw [mode] at hs
  exact ⟨hs.1, hs.2.1⟩

theorem installed_runtime_has_observed_cli {required : Requirements}
    {s : Simulation} (h : complete required s) (mode : s.mode = .installed) :
    ∃ c ∈ s.cases, c.name = s.installedRuntime ∧ c.calls ≠ [] := by
  have hs := h.2.2.2
  rw [mode] at hs
  exact hs.2.2

theorem binary_requires_positive_commands_and_repair {required : Requirements}
    {s : Simulation} (h : complete required s) (mode : s.mode = .binary) :
    0 < s.workCalls ∧ 0 < s.skillCalls ∧ s.repairCalls ≠ [] ∧
      s.repairAssertions ≠ [] ∧ s.repairPassed = true := by
  have hs := h.2.2.2
  rw [mode] at hs
  exact hs.2

theorem binary_missing_required_evidence_rejected {required : Requirements}
    {s : Simulation} (mode : s.mode = .binary) {field : Nat}
    (needed : field ∈ required.binaryFields) (missing : field ∉ s.binaryEvidence) :
    ¬ complete required s := by
  intro valid
  have hs := valid.2.2.2
  rw [mode] at hs
  exact missing (hs.1 needed)

theorem disjoint_scopes_cannot_substitute {required : Requirements}
    {s : Simulation} (h : complete required s)
    (disjoint : Disjoint (required.scenarios .binary) (required.scenarios .installed))
    (nonempty : (required.scenarios s.mode).Nonempty) :
    ¬ complete required {s with mode := match s.mode with | .binary => .installed | .installed => .binary} := by
  intro other
  have eqsets := h.2.1.symm.trans other.2.1
  obtain ⟨name, hn⟩ := nonempty
  have hb : name ∈ required.scenarios .binary := by cases hm : s.mode <;> simp_all
  have hi : name ∈ required.scenarios .installed := by cases hm : s.mode <;> simp_all
  exact Finset.disjoint_left.mp disjoint hb hi

end AgentWorkKit.CI.Scenarios
