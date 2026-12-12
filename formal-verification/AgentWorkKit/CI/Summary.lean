module

public import AgentWorkKit.CI.Provenance

@[expose] public section

namespace AgentWorkKit.CI.Summary

-- ai-maintainer-instructions/github/actions/summary.md; normalization/{summary,
-- status,base,rust,diagnostics}.py. Formal terminal result is never recomputed
-- from rows, diagnostics, publication state, rendering success or completeness.
inductive Publication | notPublished | draft | published | unavailable
  deriving DecidableEq, Repr
inductive Availability | available | unavailable | notExecuted | notMeasured | notApplicable
  deriving DecidableEq, Repr
inductive Comparison | matched | mismatch | unavailable | notExecuted | notApplicable
  deriving DecidableEq, Repr

structure Data (α : Type) where
  value : Option α
  availability : Availability

def Data.valid {α : Type} (d : Data α) : Prop :=
  d.availability = .available ↔ d.value.isSome = true

structure Document where
  terminal : Outcome
  complete : Bool
  publication : Publication
  rows : List Outcome
  deriving DecidableEq, Repr

def normalize (terminal : Outcome) (allRequiredData : Bool)
    (publication : Publication) (rows : List Outcome) : Document :=
  ⟨terminal, allRequiredData, publication, rows⟩

theorem terminal_is_authoritative (o : Outcome) (complete : Bool)
    (pub : Publication) (rows : List Outcome) :
    (normalize o complete pub rows).terminal = o := rfl

theorem supporting_rows_cannot_change_result (o : Outcome) (c d : Bool)
    (p q : Publication) (a b : List Outcome) :
    (normalize o c p a).terminal = (normalize o d q b).terminal := rfl

theorem failed_complete_and_passed_incomplete_are_reachable :
    (normalize .failed true .published [.failed]).complete = true ∧
    (normalize .failed true .published [.failed]).terminal = .failed ∧
    (normalize .passed false .unavailable []).terminal = .passed ∧
    (normalize .passed false .unavailable []).complete = false := by decide

-- normalization/diagnostics.collect distinguishes trustworthy validation failure
-- from evidence problems; only the latter makes the document incomplete.
inductive Diagnostic | failure | consistency | evidence | environment
  deriving DecidableEq, Repr

def completeFrom (diagnostics : List Diagnostic) : Bool :=
  !diagnostics.contains .evidence

theorem any_missing_invalid_or_conflicting_evidence_is_incomplete {ds : List Diagnostic}
    (h : Diagnostic.evidence ∈ ds) : completeFrom ds = false := by
  simp [completeFrom, h]

theorem trustworthy_failure_and_environment_skip_can_be_complete :
    completeFrom [.failure, .environment] = true := rfl

theorem completeness_requires_no_evidence_issue {ds : List Diagnostic}
    (h : completeFrom ds = true) : Diagnostic.evidence ∉ ds := by
  simpa [completeFrom] using h

-- A shared Package runner field is published only when both Host records agree.
-- Keep independently matching fields even if a different field conflicts.
def commonField {α : Type} [DecidableEq α] (left right : Option α) : Option α :=
  if left = right then left else none

theorem matching_environment_field_retained {α : Type} [DecidableEq α] (v : α) :
    commonField (some v) (some v) = some v := by simp [commonField]

theorem conflicting_or_missing_environment_not_fabricated {α : Type} [DecidableEq α]
    (left right : Option α) (h : left ≠ right) : commonField left right = none := by
  simp [commonField, h]

theorem zero_is_available : (Data.mk (some 0) .available).valid := by simp [Data.valid]

theorem unavailable_never_supplies_zero {d : Data Nat} (valid : d.valid)
    (h : d.availability ≠ .available) : d.value ≠ some 0 := by
  intro eq
  apply h
  exact valid.mpr (by simp [eq])

-- Child rows/Host/Phase results require their own record. A skipped parent can
-- establish nonexecution; failed/cancelled parents cannot invent child results.
def child (parent : Outcome) (own : Option Outcome) : Outcome :=
  match own with
  | some o => if parent = .skipped then .skipped else o
  | none => if parent = .skipped then .skipped else .unavailable

def childConflict (parent : Outcome) (own : Option Outcome) : Bool :=
  parent == .skipped && own.isSome && own != some .skipped

theorem child_own_result_survives_parent (parent own : Outcome) (h : parent ≠ .skipped) :
    child parent (some own) = own := by simp [child, h]

theorem skipped_parent_with_conflicting_child_is_diagnosed :
    child .skipped (some .passed) = .skipped ∧
      childConflict .skipped (some .passed) = true := by decide

theorem failed_cancelled_parent_does_not_invent_child :
    child .failed none = .unavailable ∧ child .cancelled none = .unavailable ∧
    child .passed none = .unavailable ∧ child .skipped none = .skipped := by decide

-- Duration accepts actual nonnegative parsed measurements only after the
-- producing attempt was resolved; timing of another attempt cannot fill a gap.
def duration (expected : Nat) (observed : Option Nat) (seconds : Option Nat) : Option Nat :=
  if observed = some expected then seconds else none

theorem unconfirmed_duration_unavailable (a : Nat) (seconds : Option Nat) :
    duration a none seconds = none := rfl

theorem old_attempt_cannot_feed_current_elapsed (a old : Nat) (seconds : Option Nat)
    (h : old ≠ a) : duration a (some old) seconds = none := by simp [duration, h]

theorem measured_zero_is_preserved (a : Nat) : duration a (some a) (some 0) = some 0 := by
  simp [duration]

-- Only trusted, source-bound child data may produce a row; unresolved success
-- becomes Unavailable while a directly observed failure can remain visible.
def unresolvedStep (o : Outcome) : Outcome := if o = .passed then .unavailable else o

theorem unconfirmed_success_cannot_be_displayed_as_passed :
    unresolvedStep .passed = .unavailable := rfl

theorem unconfirmed_failure_remains_visible :
    unresolvedStep .failed = .failed ∧ unresolvedStep .cancelled = .cancelled ∧
      unresolvedStep .timedOut = .timedOut := by decide

-- Only complete, nonconflicting, formally consumed evidence proves Matched.
def chainComparison (consumed complete conflict notExecuted : Bool) : Comparison :=
  if conflict then .mismatch else if notExecuted then .notExecuted
  else if consumed && complete then .matched else .unavailable

theorem observed_only_cannot_prove_matched (complete conflict notExecuted : Bool) :
    chainComparison false complete conflict notExecuted ≠ .matched := by
  cases conflict <;> cases notExecuted <;> simp [chainComparison]

theorem contradiction_is_mismatch (consumed complete notExecuted : Bool) :
    chainComparison consumed complete true notExecuted = .mismatch := rfl

-- sources/api.release_state and normalization/release.normalize_publication:
-- absence from a public read is not evidence that a private Draft does not exist.
-- Genuine API visibility and producer-side publication effects remain external.
structure ReleaseObservation where
  listed : Option Bool -- some true = draft; some false = published
  querySucceeded : Bool
  firstAttempt : Bool
  candidateAvailable : Bool
  draftCreated : Bool
  draftNotExecuted : Bool
  publishNotExecuted : Bool
  conflict : Bool
  deriving DecidableEq, Repr

def publication (r : ReleaseObservation) : Publication :=
  if r.conflict || !r.querySucceeded then .unavailable else
    match r.listed with
    | some true => .draft
    | some false => .published
    | none => if r.draftCreated && r.publishNotExecuted then .draft else
        if r.firstAttempt && r.candidateAvailable && r.draftNotExecuted &&
          r.publishNotExecuted then .notPublished else .unavailable

theorem invisible_draft_cannot_be_assumed_absent (r : ReleaseObservation)
    (h : r.listed = none) (notConfirmed : r.draftCreated = false)
    (bad : r.firstAttempt = false ∨ r.candidateAvailable = false ∨
      r.draftNotExecuted = false ∨ r.publishNotExecuted = false) :
    publication r = .unavailable := by
  unfold publication
  split
  · rfl
  · rw [h]
    simp only [notConfirmed, Bool.false_and, Bool.false_eq_true, ↓reduceIte]
    rcases bad with h | h | h | h <;> simp [h]

theorem confirmed_draft_does_not_require_public_visibility :
    publication ⟨none, true, true, true, true, false, true, false⟩ = .draft := rfl

-- Credentials Bootstrap (pr-release-credentials-validation.yml) reads only the
-- anonymous public fixed Workflow SHA. Fetch/checkout/HEAD/symlink/isolation are
-- observations verified by native bootstrap tests, not properties of Git proved here.
structure Credentials where
  trustedSha : Nat
  checkedOutSha : Nat
  publicRepository : Bool
  fetchSucceeded : Bool
  packagePresent : Bool
  noSymlink : Bool
  isolatedEnvironment : Bool
  summaryDataComplete : Bool
  outcome : Outcome
  deriving DecidableEq, Repr

def Credentials.valid (c : Credentials) : Prop :=
  c.trustedSha ≠ 0 ∧ c.checkedOutSha = c.trustedSha ∧ c.publicRepository = true ∧
    c.fetchSucceeded = true ∧ c.packagePresent = true ∧ c.noSymlink = true ∧
    c.isolatedEnvironment = true

instance (c : Credentials) : Decidable c.valid := by
  unfold Credentials.valid
  infer_instance

inductive Read | trustedPackage | formalCredentialOutcome | credentialsStart
  | workflowSha | jobsApi | artifact | prCode | secret | checkoutMetadata
  deriving DecidableEq, Repr

def credentialReads : List Read :=
  [.trustedPackage, .formalCredentialOutcome, .credentialsStart, .workflowSha]

theorem credentials_excludes_untrusted_code_tokens_and_repository_sources :
    Read.prCode ∉ credentialReads ∧ Read.secret ∉ credentialReads ∧
    Read.jobsApi ∉ credentialReads ∧ Read.artifact ∉ credentialReads ∧
    Read.checkoutMetadata ∉ credentialReads := by decide

def credentialDocument (c : Credentials) : Option Document :=
  if c.valid then some (normalize c.outcome
    (c.summaryDataComplete && c.outcome != .unavailable) .unavailable [c.outcome]) else none

theorem credentials_wrong_sha_or_failed_bootstrap_rejected (c : Credentials)
    (bad : c.checkedOutSha ≠ c.trustedSha ∨ c.fetchSucceeded = false ∨
      c.isolatedEnvironment = false ∨ c.publicRepository = false) :
    credentialDocument c = none := by
  unfold credentialDocument
  have : ¬ c.valid := by
    unfold Credentials.valid
    rcases bad with h | h | h | h <;> simp_all
  simp [this]

theorem credentials_failure_keeps_formal_result {c : Credentials} (h : c.valid) :
    (credentialDocument c).map Document.terminal = some c.outcome := by
  simp [credentialDocument, h, normalize]

theorem unavailable_credential_outcome_is_incomplete {c : Credentials}
    (h : c.valid) (missing : c.outcome = .unavailable) :
    (credentialDocument c).map Document.complete = some false := by
  simp [credentialDocument, h, normalize, missing]

-- generate.py composes before one append; rendering/budget never mutates the
-- formal state. Output bytes/escaping/budget and real file append remain tests.
structure Run where
  formal : Outcome
  output : List Document

def append (r : Run) (d : Document) : Run := ⟨r.formal, r.output ++ [d]⟩

theorem summary_is_not_a_gate (r : Run) (d : Document) : (append r d).formal = r.formal := rfl

-- Detail selection represents the renderer's UTF-8 budget boundary after the
-- required core fits. Omitting already obtained details cannot change provenance,
-- formal result or completeness. Actual Markdown escaping and byte counting are
-- test_document/rendering responsibilities, not cryptographic privacy claims.
structure Rendered where
  core : Document
  details : List Nat

def selectDetails (d : Rendered) (budget : Nat) : Rendered :=
  ⟨d.core, d.details.take budget⟩

theorem budget_trimming_preserves_result_completeness_publication (d : Rendered) (b : Nat) :
    (selectDetails d b).core = d.core := rfl

theorem successful_generation_appends_once (r : Run) (d : Document) :
    (append r d).output.length = r.output.length + 1 := by simp [append]

theorem interrupted_before_append_preserves_output (r : Run) :
    (if false then append r (normalize .unavailable false .unavailable []) else r).output =
      r.output := rfl

end AgentWorkKit.CI.Summary
