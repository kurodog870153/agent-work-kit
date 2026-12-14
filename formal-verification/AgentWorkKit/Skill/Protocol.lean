module

public import AgentWorkKit.Skill.Obligations
public import Cslib.Foundations.Relation.Preserves

@[expose] public section
namespace AgentWorkKit.Skill.Protocol

-- Sources: skills/shared/bootstrap.md Capability awareness / loading;
-- skills/work/SKILL.md, skills/work/instructions/instructions.md;
-- skills/tooling/SKILL.md, skills/tooling/instructions/instructions.md;
-- .github/scripts/release/host_simulation/scenarios/capability.py:
-- recommend_before_write, retain_declined_capability, resume_formal_decisions,
-- mixed_capability_reply, activate_skills_independently and select_tooling_policies.
-- Applicability, material value, context identity and the truth of user
-- decisions remain reviewed external facts, not keyword classification.
inductive Decision where
  | use | decline
  deriving DecidableEq, Repr

structure ConfirmedDecision where
  context : Nat
  decision : Decision
  deriving DecidableEq, Repr

structure Capability where
  context : Nat
  applicable : Bool
  valuable : Bool
  decision : Option ConfirmedDecision
  sameContextEvidence : Bool
  deriving DecidableEq, Repr

def currentDecision (c : Capability) : Option Decision := do
  let d ← c.decision
  if d.context = c.context ∧ c.sameContextEvidence = true then some d.decision else none

-- A retained decision is not an instruction to invoke an inapplicable capability
-- or permission for a tool operation. Applicability is checked at its use boundary.
inductive Assessment where
  | ordinary | recommendAndWait | selected | declined
  deriving DecidableEq, Repr

def assess (c : Capability) : Assessment :=
  match currentDecision c with
  | some .use => .selected
  | some .decline => .declined
  | none => if c.applicable && c.valuable then .recommendAndWait else .ordinary

theorem recommendation_has_exact_conditions (c : Capability) :
    assess c = .recommendAndWait ↔ currentDecision c = none ∧
      c.applicable = true ∧ c.valuable = true := by
  cases h : currentDecision c with
  | none => simp [assess, h, Bool.and_eq_true]
  | some d => cases d <;> simp [assess, h]

theorem selected_capability_is_not_reconfirmed (c : Capability)
    (valid : currentDecision c = some .use) : assess c = .selected := by simp [assess, valid]

theorem declined_capability_is_not_recommended_again (c : Capability)
    (valid : currentDecision c = some .decline) : assess c = .declined := by simp [assess, valid]

theorem missing_resume_evidence_cannot_imply_consent (c : Capability)
    (unknown : c.sameContextEvidence = false) : currentDecision c = none := by
  cases h : c.decision <;> simp [currentDecision, h, unknown]

theorem material_context_change_invalidates_prior_decision (c : Capability)
    (d : ConfirmedDecision) (found : c.decision = some d) (changed : d.context ≠ c.context) :
    currentDecision c = none := by simp [currentDecision, found, changed]

theorem ordinary_question_needs_no_formal_capability (context : Nat) :
    assess ⟨context, false, false, none, false⟩ = .ordinary := rfl

inductive Trigger where
  | activation | request | materialChange | stageComplete | resume | individualCall
  deriving DecidableEq, Repr

def evaluateAt : Trigger → Bool
  | .individualCall => false
  | _ => true

theorem evaluation_is_at_context_boundaries (trigger : Trigger) :
    evaluateAt trigger = true ↔ trigger ≠ .individualCall := by cases trigger <;> decide

-- Shared's native-Discovery-driven recommendation branch. Direct user selection
-- and initial independent activation use their own legitimate Skill entry;
-- they do not acquire this branch's discovery-Metadata precondition.
def otherSkillMayActivate (sharedLoaded discoveryAvailable : Bool) (c : Capability) : Prop :=
  sharedLoaded = true ∧ discoveryAvailable = true ∧ currentDecision c = some .use ∧
    c.applicable = true

theorem native_discovery_or_decision_cannot_be_invented (shared discovery : Bool)
    (c : Capability) (absent : discovery = false ∨ currentDecision c ≠ some .use) :
    ¬ otherSkillMayActivate shared discovery c := by
  rintro ⟨_, available, selected, _⟩
  exact absent.elim (fun h => by simp [h] at available) (fun h => h selected)

theorem previously_selected_but_inapplicable_capability_cannot_activate
    (shared discovery : Bool) (c : Capability) (inapplicable : c.applicable = false) :
    ¬ otherSkillMayActivate shared discovery c := by simp [otherSkillMayActivate, inapplicable]

-- Only the Host supplies authorization. Neither confirmation nor instruction
-- selection changes it. These transient choices are not formal Work records.
def choose {Work Authority : Type} (work : Work) (authority : Authority)
    (c : Capability) : Work × Authority × Assessment := (work, authority, assess c)

theorem choosing_capabilities_preserves_records_and_authority {W A : Type}
    (w : W) (a : A) (c : Capability) :
    (choose w a c).1 = w ∧ (choose w a c).2.1 = a := ⟨rfl, rfl⟩

-- One reply can provide separate decisions for any number of capabilities.
-- An omitted answer leaves that capability's current evidence untouched.
def applyReply (c : Capability) (reply : Option Decision) : Capability :=
  match reply with
  | none => c
  | some decision =>
    { c with decision := some ⟨c.context, decision⟩, sameContextEvidence := true }

theorem reply_for_one_capability_is_independent {Id : Type}
    (capabilities otherCapabilities : Id → Capability) (reply otherReply : Id → Option Decision)
    (id : Id) (sameCapability : capabilities id = otherCapabilities id)
    (sameReply : reply id = otherReply id) :
    assess (applyReply (capabilities id) (reply id)) =
      assess (applyReply (otherCapabilities id) (otherReply id)) := by
  rw [sameCapability, sameReply]

theorem omitted_reply_preserves_assessment (c : Capability) :
    assess (applyReply c none) = assess c := rfl

theorem mixed_reply_can_select_decline_and_leave_pending (c : Capability)
    (pending : currentDecision c = none) (applicable : c.applicable = true)
    (valuable : c.valuable = true) :
    assess (applyReply c (some .use)) = .selected ∧
    assess (applyReply c (some .decline)) = .declined ∧
    assess (applyReply c none) = .recommendAndWait := by
  refine ⟨?_, ?_, (recommendation_has_exact_conditions c).2 ⟨pending, applicable, valuable⟩⟩
  · apply selected_capability_is_not_reconfirmed
    simp [applyReply, currentDecision]
  · apply declined_capability_is_not_recommended_again
    simp [applyReply, currentDecision]

theorem mixed_reply_is_reachable :
    let first : Capability := ⟨1, true, true, none, false⟩
    let second : Capability := ⟨2, true, true, none, false⟩
    let third : Capability := ⟨3, true, true, none, false⟩
    assess (applyReply first (some .use)) = .selected ∧
    assess (applyReply second (some .decline)) = .declined ∧
    assess (applyReply third none) = .recommendAndWait := by
  decide

-- Instruction loading is a partial order, not a fixed sequence of queries.
-- Entry validation precedes trusting Shared; Shared precedes own Root; Root
-- precedes child exploration and capability assessment; resolve/switch still
-- checks the complete selected ancestor/reference set through Resolution.
inductive LoadFact where
  | entry | shared | root | childMetadata | resolved
  deriving DecidableEq, Repr

def prerequisites : LoadFact → List LoadFact
  | .entry => []
  | .shared => [.entry]
  | .root => [.shared]
  | .childMetadata => [.root]
  | .resolved => [.root]

def ordered (observed : Finset LoadFact) : Prop :=
  ∀ f ∈ observed, ∀ p ∈ prerequisites f, p ∈ observed

inductive Load : Finset LoadFact → Finset LoadFact → Prop
  | establish (observed : Finset LoadFact) (f : LoadFact)
      (evidence : ∀ p ∈ prerequisites f, p ∈ observed) :
      Load observed (insert f observed)

theorem loading_preserves_order {before after : Finset LoadFact}
    (step : Load before after) (prior : ordered before) : ordered after := by
  cases step with
  | establish f evidence =>
    intro g member p required
    rcases Finset.mem_insert.mp member with rfl | previous
    · exact Finset.mem_insert_of_mem (evidence p required)
    · exact Finset.mem_insert_of_mem (prior g previous p required)

theorem every_loading_history_preserves_order {before after : Finset LoadFact}
    (steps : Relation.ReflTransGen Load before after) (prior : ordered before) : ordered after := by
  have keeps : Relation.Preserves Load ordered := fun _ _ h => loading_preserves_order h
  exact (Relation.preserves_reflTransGen_iff.mpr keeps) steps prior

theorem initial_loading_state_is_legal : ordered ∅ := by simp [ordered]

theorem leaf_only_loading_is_rejected : ¬ ordered {.resolved} := by
  intro legal
  have := legal .resolved (by simp) .root (by simp [prerequisites])
  simp at this

theorem root_before_shared_is_rejected : ¬ Load ∅ {.root} := by
  intro step
  have legal := loading_preserves_order step initial_loading_state_is_legal
  have := legal .root (by simp) .shared (by simp [prerequisites])
  simp at this

theorem nonempty_loading_success_is_reachable :
    Relation.ReflTransGen Load ∅ {.entry, .shared, .root, .resolved} := by
  have a : Load ∅ {.entry} := .establish ∅ .entry (by simp [prerequisites])
  have b : Load {.entry} (insert .shared {.entry}) :=
    .establish {.entry} .shared (by simp [prerequisites])
  have c : Load (insert .shared {.entry}) (insert .root (insert .shared {.entry})) :=
    .establish _ .root (by simp [prerequisites])
  have d : Load (insert .root (insert .shared {.entry}))
      (insert .resolved (insert .root (insert .shared {.entry}))) :=
    .establish _ .resolved (by simp [prerequisites])
  have trace := (Relation.ReflTransGen.single a).trans
    ((Relation.ReflTransGen.single b).trans
      ((Relation.ReflTransGen.single c).trans (Relation.ReflTransGen.single d)))
  convert trace using 1; decide

-- Reassessment removes only invalidated current facts, not historical records.
-- A dependency-closed invalidation prevents stale descendant certificates.
def invalidate (observed affected : Finset LoadFact) : Finset LoadFact := observed \ affected

theorem independent_loading_evidence_is_preserved (observed affected : Finset LoadFact)
    (f : LoadFact) (valid : f ∈ observed) (unaffected : f ∉ affected) :
    f ∈ invalidate observed affected := Finset.mem_sdiff.mpr ⟨valid, unaffected⟩

theorem invalidation_requires_dependent_revalidation (observed affected : Finset LoadFact)
    (prior : ordered observed)
    (closed : ∀ f ∈ observed, ∀ p ∈ prerequisites f, p ∈ affected → f ∈ affected) :
    ordered (invalidate observed affected) := by
  intro f hf p hp
  obtain ⟨present, retained⟩ := Finset.mem_sdiff.mp hf
  exact Finset.mem_sdiff.mpr ⟨prior f present p hp, fun bad => retained (closed f present p hp bad)⟩

end AgentWorkKit.Skill.Protocol
