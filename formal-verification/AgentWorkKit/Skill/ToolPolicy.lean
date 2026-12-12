module

public import AgentWorkKit.Skill.Protocol

@[expose] public section
namespace AgentWorkKit.Skill.ToolPolicy

-- Sources: skills/tooling/instructions/instructions.md; capabilities,
-- interfaces/{instructions,mcp/instructions}.md; families/{serena,tree-sitter};
-- capabilities/code-analysis/{instructions,ast/instructions,lsp/instructions}.md.
-- Real tool discovery, parser fitness, project/session binding, byte/range
-- interpretation, network/recipient authorization and observed IO are external
-- facts. A family/interface name or output text is not evidence of those facts.
inductive Policy where
  | analysis | ast | lsp | mcp | serena | treeSitter
  deriving DecidableEq, Repr

inductive Effect where
  | read | write | externalAccess | egress | unknown
  deriving DecidableEq, Repr

structure Binding where
  workspace : Nat
  project : Nat
  realpath : Nat
  revision : Nat
  session : Nat
  parserOrIndex : Nat
  deriving DecidableEq, Repr

structure Operation where
  target : Nat
  effect : Effect
  current : Binding
  deriving DecidableEq, Repr

structure Evidence where
  observed : Binding
  available : Bool
  fitForQuestion : Bool
  completeForClaim : Bool
  materialDisagreementResolved : Bool
  observedAfterUncertainEffect : Bool
  previousEffectUncertain : Bool
  deriving DecidableEq, Repr

def selectionOK (selected required applicable : Finset Policy) : Prop :=
  required ⊆ selected ∧ selected ⊆ applicable

def admissible (operation : Operation) (evidence : Evidence)
    (authorized : Nat → Effect → Prop) (selected required applicable : Finset Policy)
    (mandatoryCompatible : Prop) : Prop :=
  selectionOK selected required applicable ∧ mandatoryCompatible ∧
    evidence.available = true ∧ evidence.fitForQuestion = true ∧
    evidence.completeForClaim = true ∧ evidence.materialDisagreementResolved = true ∧
    evidence.observed = operation.current ∧ operation.effect ≠ .unknown ∧
    authorized operation.target operation.effect ∧
    (evidence.previousEffectUncertain = true → evidence.observedAfterUncertainEffect = true)

theorem policy_dimensions_do_not_imply_one_another :
    selectionOK {.serena} {.serena} {.serena} ∧
    .mcp ∉ ({.serena} : Finset Policy) ∧ .lsp ∉ ({.serena} : Finset Policy) ∧
    selectionOK {.treeSitter} {.treeSitter} {.treeSitter} ∧
    .ast ∉ ({.treeSitter} : Finset Policy) := by
  unfold selectionOK
  decide

theorem inapplicable_policy_is_rejected (selected required applicable : Finset Policy)
    (p : Policy) (chosen : p ∈ selected) (wrong : p ∉ applicable) :
    ¬ selectionOK selected required applicable := fun allowed => wrong (allowed.2 chosen)

theorem missing_mandatory_policy_is_rejected (selected required applicable : Finset Policy)
    (p : Policy) (needed : p ∈ required) (missing : p ∉ selected) :
    ¬ selectionOK selected required applicable := fun allowed => missing (allowed.1 needed)

theorem any_stale_binding_blocks_reliance (operation : Operation) (evidence : Evidence)
    (authorized : Nat → Effect → Prop) (selected required applicable : Finset Policy)
    (compatible : Prop) (stale : evidence.observed ≠ operation.current) :
    ¬ admissible operation evidence authorized selected required applicable compatible := by
  intro allowed
  exact stale allowed.2.2.2.2.2.2.1

theorem unknown_effects_are_never_readonly (operation : Operation) (evidence : Evidence)
    (authorized : Nat → Effect → Prop) (selected required applicable : Finset Policy)
    (compatible : Prop) (unknown : operation.effect = .unknown) :
    ¬ admissible operation evidence authorized selected required applicable compatible := by
  intro allowed
  exact allowed.2.2.2.2.2.2.2.1 unknown

theorem selecting_policy_cannot_grant_authority (operation : Operation) (evidence : Evidence)
    (selected required applicable : Finset Policy) (compatible : Prop) :
    ¬ admissible operation evidence (fun _ _ => False) selected required applicable compatible := by
  intro allowed
  exact allowed.2.2.2.2.2.2.2.2.1

theorem uncertain_effects_require_actual_observation (operation : Operation) (evidence : Evidence)
    (authorized : Nat → Effect → Prop) (selected required applicable : Finset Policy)
    (compatible : Prop) (allowed : admissible operation evidence authorized selected required applicable compatible)
    (uncertain : evidence.previousEffectUncertain = true) :
    evidence.observedAfterUncertainEffect = true := allowed.2.2.2.2.2.2.2.2.2 uncertain

-- Host observations and policy selection do not execute tools or alter Work.
-- An arbitrary low-trust output can change neither the authorization map nor
-- the actual source binding. Its text is deliberately absent from admissible.
def receive {Work : Type} (work : Work) (authority : Finset (Nat × Effect))
    (observed : Binding) (_output : String) : Work × Finset (Nat × Effect) × Binding :=
  (work, authority, observed)

theorem tool_output_cannot_change_records_authority_or_binding {Work : Type}
    (work : Work) (authority : Finset (Nat × Effect)) (observed : Binding) (x y : String) :
    receive work authority observed x = receive work authority observed y ∧
    (receive work authority observed x).1 = work ∧
    (receive work authority observed x).2.1 = authority := ⟨rfl, rfl, rfl⟩

-- Fresh parser evidence for syntax does not entail semantic fitness. LSP,
-- AST and Family/Interface obligations compose only for the actual operation.
def syntaxEvidence : Evidence := ⟨⟨1, 2, 3, 4, 5, 6⟩, true, true, true, true, false, false⟩
def observedRead : Operation := ⟨3, .read, ⟨1, 2, 3, 4, 5, 6⟩⟩

theorem authorized_complete_read_is_reachable :
    admissible observedRead syntaxEvidence (fun target effect => target = 3 ∧ effect = .read)
      {.analysis, .ast, .treeSitter} {.analysis, .ast, .treeSitter}
      {.analysis, .ast, .treeSitter} True := by
  simp [admissible, selectionOK, observedRead, syntaxEvidence]

theorem tool_name_or_syntax_match_does_not_prove_fitness :
    ¬ admissible observedRead {syntaxEvidence with fitForQuestion := false}
      (fun _ _ => True) {.serena} {.serena} {.serena} True := by
  simp [admissible]

theorem changed_revision_requires_fresh_evidence :
    ¬ admissible {observedRead with current := ⟨1, 2, 3, 99, 5, 6⟩} syntaxEvidence
      (fun _ _ => True) {.analysis} {.analysis} {.analysis} True := by
  simp [admissible, observedRead, syntaxEvidence]

theorem unknown_effect_is_a_reachable_rejection :
    ¬ admissible {observedRead with effect := .unknown} syntaxEvidence
      (fun _ _ => True) ∅ ∅ ∅ True := by simp [admissible]

-- Reporting completeness is separate from tool success. Exact wording,
-- accessibility of a source location and truth of observations are reviewed
-- externally; a complete set of field labels does not prove their content.
inductive ReportField where
  | toolIdentity | operation | target | sourceState | result | effects | validation | limitations
  | policySelection | question | parserGrammar | parseCompleteness | serverTool
  deriving DecidableEq, Repr

def requiredReport (selected : Finset Policy) : Finset ReportField :=
  {.toolIdentity, .operation, .target, .sourceState, .result, .effects, .validation, .limitations,
    .policySelection} ∪
    (if .analysis ∈ selected ∨ .ast ∈ selected ∨ .lsp ∈ selected then {.question} else ∅) ∪
    (if .ast ∈ selected ∨ .treeSitter ∈ selected then {.parserGrammar, .parseCompleteness} else ∅) ∪
    (if .mcp ∈ selected then {.serverTool} else ∅)

def reportComplete (selected : Finset Policy) (present : Finset ReportField) : Prop :=
  requiredReport selected ⊆ present

theorem required_reporting_fields_cannot_be_omitted (selected : Finset Policy)
    (present : Finset ReportField) (field : ReportField)
    (required : field ∈ requiredReport selected) (absent : field ∉ present) :
    ¬ reportComplete selected present := fun complete => absent (complete required)

theorem reporting_more_than_success_is_required (selected : Finset Policy) :
    ¬ reportComplete selected {.result} := by
  intro complete
  have := complete (show ReportField.limitations ∈ requiredReport selected by simp [requiredReport])
  simp at this

theorem complete_operation_report_is_reachable (selected : Finset Policy) :
    reportComplete selected (requiredReport selected) := Finset.Subset.refl _

end AgentWorkKit.Skill.ToolPolicy
