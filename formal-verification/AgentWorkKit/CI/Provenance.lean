module

public import AgentWorkKit.CI.Evidence

@[expose] public section

namespace AgentWorkKit.CI.Provenance

-- workflow_summary/sources/jobs.py: validation_producer, observed_artifact_producer,
-- collect_jobs; normalization/status.py: with_evidence. Workflow/API parsing and
-- truthful Step outcomes are external. A present invalid output is not absence.
inductive Forwarded | absent | supplied (attempt : Nat) deriving DecidableEq, Repr
inductive Use | consumed | observed deriving DecidableEq, Repr

structure Job where
  id : Nat
  attempt : Option Nat
  outcome : Outcome
  uploadPassed : Bool
  executionChecked : Bool
  deriving DecidableEq, Repr

structure Source where
  origin : Origin
  use : Use
  job : Option Nat
  deriving DecidableEq, Repr

def terminalBlocked (o : Outcome) : Bool :=
  o == .failed || o == .cancelled || o == .skipped || o == .timedOut

def makeOrigin (c : Context) (p : Platform) (a : Nat) : Origin :=
  ⟨c.repository, c.run, c.commit, p, a⟩

def select (c : Context) (p : Platform) (terminal : Outcome)
    (forwarded : Forwarded) (job : Job) : Option Source :=
  match forwarded with
  | .supplied a =>
    if 0 < a ∧ a ≤ c.attempt then
      some ⟨makeOrigin c p a, .consumed, if job.attempt = some a ∧ 0 < job.id then some job.id else none⟩
    else none
  | .absent =>
    match job.attempt with
    | none => none
    | some a =>
      if terminalBlocked terminal ∧ 0 < a ∧ a ≤ c.attempt ∧ 0 < job.id ∧
          job.uploadPassed = true ∧ job.executionChecked = true then
        some ⟨makeOrigin c p a, .observed, some job.id⟩
      else none

theorem supplied_attempt_is_exact {c : Context} {p : Platform} {o : Outcome}
    {a : Nat} {j : Job} {s : Source} (h : select c p o (.supplied a) j = some s) :
    s.origin.attempt = a ∧ s.use = .consumed ∧ s.origin.inContext c := by
  simp only [select] at h
  split at h
  next ha => cases h; simp [makeOrigin, Origin.inContext, ha]
  next => contradiction

theorem invalid_supplied_attempt_never_falls_back (c : Context) (p : Platform)
    (o : Outcome) (j : Job) (a : Nat) (bad : a = 0 ∨ c.attempt < a) :
    select c p o (.supplied a) j = none := by
  simp only [select]
  have : ¬ (0 < a ∧ a ≤ c.attempt) := by omega
  simp [this]

theorem no_forwarded_output_never_proves_consumption {c : Context} {p : Platform}
    {o : Outcome} {j : Job} {s : Source} (h : select c p o .absent j = some s) :
    s.use = .observed := by
  cases ha : j.attempt with
  | none => simp [select, ha] at h
  | some a =>
    simp only [select, ha] at h
    split at h
    · cases h; rfl
    · contradiction

theorem observed_requires_resolved_uploaded_job {c : Context} {p : Platform}
    {o : Outcome} {j : Job} {s : Source} (h : select c p o .absent j = some s) :
    j.attempt = some s.origin.attempt ∧ j.uploadPassed = true ∧
      j.executionChecked = true ∧ 0 < j.id ∧ terminalBlocked o = true := by
  cases ha : j.attempt with
  | none => simp [select, ha] at h
  | some a =>
    simp only [select, ha] at h
    split at h
    · rename_i valid
      cases h
      simp_all [makeOrigin]
    · contradiction

theorem successful_terminal_without_outputs_is_unavailable (c : Context) (p : Platform) (j : Job) :
    select c p .passed .absent j = none := by
  cases ha : j.attempt <;> simp [select, ha, terminalBlocked]

theorem unconfirmed_attempt_is_unavailable (c : Context) (p : Platform) (o : Outcome) (j : Job) :
    select c p o .absent {j with attempt := none} = none := rfl

-- Latest snapshot IDs must be resolved by their own attempt. No older job with
-- the same display name can fill an unread/conflicting latest record.
def resolveAttempt (latestId : Nat) (record : Option (Nat × Nat)) : Option Nat :=
  match record with
  | some (id, attempt) => if id = latestId ∧ 0 < attempt then some attempt else none
  | none => none

theorem mismatched_latest_job_not_resolved (latest old a : Nat) (h : old ≠ latest) :
    resolveAttempt latest (some (old, a)) = none := by simp [resolveAttempt, h]

theorem unread_latest_never_uses_history (id : Nat) : resolveAttempt id none = none := rfl

theorem resolved_attempt_binds_job_id {latest id a actual : Nat}
    (h : resolveAttempt latest (some (id, a)) = some actual) : id = latest ∧ actual = a := by
  simp only [resolveAttempt] at h
  split at h <;> simp_all

structure Observation where
  outcome : Outcome
  attempt : Nat
  deriving DecidableEq, Repr

def combine (step record : Observation) : Observation :=
  if record.attempt < step.attempt ∧ step.outcome ≠ .passed then step
  else if step.outcome = .unavailable ∨ step.outcome = record.outcome then record
  else if terminalBlocked step.outcome then step else record

theorem newer_nonpassing_observation_cannot_be_masked (step record : Observation)
    (newer : record.attempt < step.attempt) (bad : step.outcome ≠ .passed) :
    combine step record = step := by simp [combine, newer, bad]

theorem observed_does_not_change_consumed_origin {c : Context} {p : Platform}
    {o : Outcome} {a : Nat} {j newer : Job}
    (ha : 0 < a ∧ a ≤ c.attempt) :
    (select c p o (.supplied a) j).map (fun s => s.origin) =
      (select c p o (.supplied a) newer).map (fun s => s.origin) := by
  simp [select, ha]

theorem same_run_explicit_reuse_is_reachable :
    ∃ s, select ⟨1, 2, 3, 2⟩ .macos .passed (.supplied 1)
      ⟨9, some 2, .failed, false, false⟩ = some s ∧
      s.origin.attempt = 1 ∧ s.use = .consumed ∧ s.job = none := by
  exact ⟨⟨⟨1, 2, 3, .macos, 1⟩, .consumed, none⟩, rfl, rfl, rfl, rfl⟩

theorem trusted_failed_upload_is_observable :
    ∃ s, select ⟨1, 2, 3, 2⟩ .macos .failed .absent
      ⟨9, some 2, .failed, true, true⟩ = some s ∧ s.use = .observed := by
  exact ⟨⟨⟨1, 2, 3, .macos, 2⟩, .observed, some 9⟩, rfl, rfl⟩

-- sources/validation.binary_simulation uses a standalone exact artifact envelope
-- or its own producer's validated embedded payload. Malformed/conflicting data
-- never falls back; transport failure may retain data with an evidence issue.
inductive Standalone
  | missing | accessFailure | invalid | payload (origin : Origin) (content : Nat)
  deriving DecidableEq, Repr

structure SimulationView where
  payload : Option Nat
  evidenceIssue : Bool
  deriving DecidableEq, Repr

def simulationView (expected : Origin) (embedded : Option Nat) (standalone : Standalone) : SimulationView :=
  match standalone with
  | .invalid => ⟨none, true⟩
  | .missing => ⟨embedded, embedded.isNone⟩
  | .accessFailure => ⟨embedded, true⟩
  | .payload origin content =>
      if origin = expected ∧ (embedded = none ∨ embedded = some content)
      then ⟨some content, false⟩ else ⟨none, true⟩

theorem invalid_standalone_cannot_fall_back (o : Origin) (embedded : Option Nat) :
    (simulationView o embedded .invalid).payload = none := rfl

theorem conflicting_simulation_cannot_fall_back (o : Origin) (a b : Nat) (h : a ≠ b) :
    simulationView o (some a) (.payload o b) = ⟨none, true⟩ := by
  simp [simulationView, h]

theorem wrong_simulation_envelope_rejected (expected actual : Origin) (payload : Nat)
    (embedded : Option Nat) (h : actual ≠ expected) :
    simulationView expected embedded (.payload actual payload) = ⟨none, true⟩ := by
  simp [simulationView, h]

theorem missing_standalone_can_use_same_producer_embedded (o : Origin) (content : Nat) :
    simulationView o (some content) .missing = ⟨some content, false⟩ := rfl

theorem transport_failure_retains_payload_and_issue (o : Origin) (content : Nat) :
    simulationView o (some content) .accessFailure = ⟨some content, true⟩ := rfl

theorem absence_of_both_simulations_cannot_succeed (o : Origin) :
    simulationView o none .missing = ⟨none, true⟩ := rfl

end AgentWorkKit.CI.Provenance
