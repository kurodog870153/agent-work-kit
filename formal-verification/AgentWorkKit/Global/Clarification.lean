module

public import Init

@[expose] public section

namespace AgentWorkKit.Global.Clarification

-- Sources: instructions/global-instructions.md §3;
-- skills/work/instructions/task/instructions.md (clarification).
-- The caller supplies the interpretation of nonblank text.

structure QuestionShape where
  id : String
  text : String
  options : List String
  optionText : String → String
  recommendation : Option String

def validQuestionShape (nonblank : String → Prop) (question : QuestionShape) : Prop :=
  nonblank question.id ∧ nonblank question.text ∧ question.options.Nodup ∧
  (∀ id ∈ question.options, nonblank id ∧ nonblank (question.optionText id)) ∧
  ∀ id, question.recommendation = some id → id ∈ question.options

-- Global clarification distinguishes missing project evidence (inspect) from
-- a material USER decision. No formal record is implied by asking a question.
structure ClarificationFacts where
  factsSurveyed : Bool
  materialUserDecisionUnknown : Bool
  irreconcilableConflict : Bool
  deriving DecidableEq

inductive ClarificationAction where
  | inspectFacts | askOneQuestion | obtainConflictDecision | proceed
  deriving DecidableEq, Repr

def clarify (facts : ClarificationFacts) : ClarificationAction :=
  if !facts.factsSurveyed then .inspectFacts
  else if facts.irreconcilableConflict then .obtainConflictDecision
  else if facts.materialUserDecisionUnknown then .askOneQuestion else .proceed

theorem clear_requirements_need_no_repeated_question :
    clarify ⟨true, false, false⟩ = .proceed := rfl

theorem unknown_project_facts_are_inspected_before_questions (unknown conflict : Bool) :
    clarify ⟨false, unknown, conflict⟩ = .inspectFacts := rfl

theorem necessary_question_and_conflict_have_distinct_causes (facts : ClarificationFacts) :
    clarify facts = .askOneQuestion ↔ facts.factsSurveyed = true ∧
      facts.irreconcilableConflict = false ∧ facts.materialUserDecisionUnknown = true := by
  cases facts with
  | mk surveyed unknown conflict =>
    cases surveyed <;> cases unknown <;> cases conflict <;> decide

-- The Host presents one numbered question with options, a recommendation
-- and a reason. User-facing wording and attribution remain external facts.
structure HostQuestion where
  question : QuestionShape
  reason : String
  numbered : Bool
  count : Nat

def properQuestion (nonblank : String → Prop) (q : HostQuestion) : Prop :=
  q.count = 1 ∧ q.numbered = true ∧ validQuestionShape nonblank q.question ∧
    q.question.options ≠ [] ∧ q.question.recommendation.isSome = true ∧ nonblank q.reason

theorem multiple_questions_violate_the_clarification_protocol (nonblank : String → Prop)
    (q : HostQuestion) (multiple : q.count ≠ 1) : ¬ properQuestion nonblank q :=
  fun valid => multiple valid.1

theorem an_actual_numbered_question_with_options_is_reachable :
    properQuestion (fun s => s ≠ "")
      ⟨⟨"question", "Choose the required format", ["pdf", "csv"], id,
        some "pdf"⟩, "Matches the confirmed consumer", true, 1⟩ := by
  simp [properQuestion, validQuestionShape]

end AgentWorkKit.Global.Clarification
