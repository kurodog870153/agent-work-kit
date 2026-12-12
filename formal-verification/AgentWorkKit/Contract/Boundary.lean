module

public import AgentWorkKit.Contract.Fields

@[expose] public section
namespace AgentWorkKit.Contract.Boundary

-- Sources: model.rs roles, schema.rs TypedData/TypedEnvelope, both CLI lib.rs,
-- work-operations/repair.rs and diagnostics tests, host_simulation/cli.py.
inductive Role where
  | semanticRequest | generatedRequest | response | artifact | envelope
  deriving DecidableEq

def callerConstructible (role : Role) : Bool := role == .semanticRequest

def requestAdmissible (role : Role) (generated : Bool) : Bool :=
  role == .semanticRequest || (role == .generatedRequest && generated)

theorem generated_request_not_caller_constructible :
    callerConstructible .generatedRequest = false := rfl

theorem generated_request_requires_generation (generated : Bool) :
    requestAdmissible .generatedRequest generated = generated := by cases generated <;> rfl

theorem response_is_not_request (generated : Bool) :
    requestAdmissible .response generated = false := by cases generated <;> rfl

structure TypedData (Value : Type) where
  schema : String
  value : Value
  deriving DecidableEq

inductive Envelope (Success Error : Type) where
  | ok (data : TypedData Success)
  | error (error : TypedData Error)
  deriving DecidableEq

def success {V E : Type} (id : String) (value : V) : Envelope V E := .ok ⟨id, value⟩
def failure {V E : Type} (id : String) (value : E) : Envelope V E := .error ⟨id, value⟩

def readSuccess {V E : Type} (expected : String) : Envelope V E → Option V
  | .ok data => if data.schema = expected then some data.value else none
  | .error _ => none

theorem success_preserves_identity_and_value {V E : Type} (id : String) (value : V) :
    @success V E id value = .ok ⟨id, value⟩ := rfl

theorem expected_schema_returns_exact_value {V E : Type} (id : String) (value : V) :
    readSuccess id (@success V E id value) = some value := by simp [readSuccess, success]

theorem wrong_schema_rejected {V E : Type} (actual expected : String) (value : V)
    (h : actual ≠ expected) : readSuccess expected (@success V E actual value) = none := by
  simp [readSuccess, success, h]

theorem error_cannot_be_success {V E : Type} (id expected : String) (value : E) :
    readSuccess expected (@failure V E id value) = none := rfl

theorem success_and_error_disjoint {V E : Type} (okId errorId : String) (v : V) (e : E) :
    success okId v ≠ failure errorId e := by simp [success, failure]

-- Contract queries and repair validation/sealing do not grant Work approval or
-- write authority. Side-effect descriptions are metadata, not authorization.
def inspect {State Authority Result : Type} (state : State) (authority : Authority)
    (result : Result) : State × Authority × Result := (state, authority, result)

theorem readonly_preserves_state_and_authority {S A R : Type} (s : S) (a : A) (r : R) :
    (inspect s a r).1 = s ∧ (inspect s a r).2.1 = a := ⟨rfl, rfl⟩

inductive Reason where
  | invalid | unknown | duplicate | unsupported | malformed
  deriving DecidableEq

-- Rejected data is deliberately not an argument to diagnostic construction.
-- A location may be an observed untrusted KEY, never a rejected field VALUE.
-- Trusted expected-shape/position facts are supplied by the typed visitor.
structure Facts where
  reason : Reason
  observedChild : Option (List String)
  expected : String
  deriving DecidableEq

structure Diagnostic where
  reason : Reason
  location : Option (List String)
  expected : String
  deriving DecidableEq

def diagnose (facts : Facts) (_rejectedValue : String) : Diagnostic :=
  ⟨facts.reason, if facts.reason = .malformed then none else facts.observedChild, facts.expected⟩

theorem rejected_values_cannot_influence_diagnostic (facts : Facts) (x y : String) :
    diagnose facts x = diagnose facts y := rfl

theorem malformed_json_has_no_fabricated_child (facts : Facts) (raw : String)
    (h : facts.reason = .malformed) : (diagnose facts raw).location = none := by
  simp [diagnose, h]

theorem unobserved_buffered_child_remains_absent (reason : Reason) (expected raw : String) :
    (diagnose ⟨reason, none, expected⟩ raw).location = none := by
  simp [diagnose]

theorem observed_child_preserved (facts : Facts) (raw : String)
    (h : facts.reason ≠ .malformed) :
    (diagnose facts raw).location = facts.observedChild := by simp [diagnose, h]

theorem reason_and_expected_shape_stable (facts : Facts) (raw : String) :
    (diagnose facts raw).reason = facts.reason ∧
      (diagnose facts raw).expected = facts.expected := ⟨rfl, rfl⟩

end AgentWorkKit.Contract.Boundary
