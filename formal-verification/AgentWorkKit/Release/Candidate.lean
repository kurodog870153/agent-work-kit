module

public import AgentWorkKit.Release.Lifecycle
public import AgentWorkKit.CI.Workflow

@[expose] public section

namespace AgentWorkKit.Release.Candidate

open AgentWorkKit.CI

-- release_publication_checks.validate_candidate: the fixed event baseline and
-- the latest published prose baseline have separate responsibilities.
structure Inputs (V : Type) where
  event : Version.Event
  context : Context
  checkout : Nat
  releaseVersion : V
  baselineVersion : V
  workspaceVersion : Nat
  members : List Version.Member
  lockNames : Finset Nat
  cliAuthority : Bool
  patternsNonempty : Bool
  metadata : Option Content.Metadata
  tag : Nat
  occupancy : Version.Occupancy
  tagOccupied : Option Bool
  releaseOccupied : Option Bool
  history : List Content.Published
  publishedBaseline : Option Content.Published
  historicalMetadata : Finset Nat
  publishedTags : Finset Nat
  relatedPulls : Finset Nat
  currentPull : Nat

-- Mapping the parsed Release VERSION to its v-prefixed tag is a native-reader
-- obligation; SemVer comparison uses a lawful precedence order, not string order.
def valid {V : Type} [LinearOrder V] (ancestor : Nat → Nat → Prop) (i : Inputs V) : Prop :=
  Version.context ancestor i.context.commit i.checkout i.event ∧
  Version.candidate i.releaseVersion i.baselineVersion ∧
  Version.workspace i.cliAuthority i.workspaceVersion i.members i.lockNames i.patternsNonempty ∧
  (∃ m, Content.resolve i.tag i.metadata = some m) ∧
  Content.latest i.history i.publishedBaseline ∧
  i.publishedTags = Content.officialTags i.history ∧
  Content.metadataAligned i.tag i.publishedTags i.historicalMetadata ∧
  match i.event with
  | .pull before _ _ _ => Version.available i.tagOccupied i.releaseOccupied ∧
      i.currentPull ∉ i.relatedPulls ∧
      (∀ p, i.publishedBaseline = some p → ancestor p.commit before)
  | .push before _ _ =>
      Version.attemptAllowed i.occupancy i.context.run i.context.attempt i.context.commit false ∧
      (∀ p, i.publishedBaseline = some p → ancestor p.commit before)
  | .unsupported => False

theorem missing_metadata_blocks_candidate {V : Type} [LinearOrder V]
    {a : Nat → Nat → Prop} {i : Inputs V} (bad : i.metadata = none) : ¬ valid a i := by
  simp [valid, bad, Content.no_pr_fallback]

theorem release_must_exceed_event_baseline {V : Type} [LinearOrder V]
    {a : Nat → Nat → Prop} {i : Inputs V} (h : valid a i) :
    i.baselineVersion < i.releaseVersion := h.2.1

theorem missing_or_failed_base_blocks_candidate {c : Context} {target : Platform → Nat}
    {hash : Finset Nat → Nat} {required : Scenarios.Requirements}
    {results : Workflow.Stage → Outcome} {e : Workflow.Evidence}
    (bad : e.leanResult ≠ .passed) :
    ¬ Workflow.Accepted c target hash required results e :=
  Workflow.external_lean_failure_blocks_gate bad

-- Whole candidate acceptance composes the existing complete base gate with the
-- domain predicates. It neither adds a real gate nor trusts parent job success.
def accepted {V : Type} [LinearOrder V] (ancestor : Nat → Nat → Prop) (i : Inputs V)
    (target : Platform → Nat) (hash : Finset Nat → Nat) (required : Scenarios.Requirements)
    (results : Workflow.Stage → Outcome) (e : Workflow.Evidence) : Prop :=
  Workflow.Accepted i.context target hash required results e ∧ valid ancestor i

theorem candidate_acceptance_retains_tested_packages {V : Type} [LinearOrder V]
    {ancestor : Nat → Nat → Prop} {i : Inputs V} {target : Platform → Nat}
    {hash : Finset Nat → Nat} {required : Scenarios.Requirements}
    {results : Workflow.Stage → Outcome} {e : Workflow.Evidence}
    (h : accepted ancestor i target hash required results e) (p : Platform) (host : Host) :
    Chain i.context target (e.binaries p) (e.packages p host) (e.installed p host) :=
  h.1.chains p host

-- Compose the full base/candidate proof with publication checks using exact package
-- equality. The signed ZIP is therefore the same bytes as the tested binary chain.
theorem candidate_to_publication_preserves_bytes {V : Type} [LinearOrder V]
    {ancestor : Nat → Nat → Prop} {i : Inputs V} {target : Platform → Nat}
    {hash : Finset Nat → Nat} {required : Scenarios.Requirements}
    {results : Workflow.Stage → Outcome} {e : Workflow.Evidence}
    {r : Lifecycle.Readiness} {d : Lifecycle.Draft}
    (candidate : accepted ancestor i target hash required results e)
    (publication : Lifecycle.ready r d)
    (samePackages : r.bundle.package = e.packages) (p : Platform) (host : Host) :
    r.bundle.observedZipDigest p host = (e.packages p host).zipDigest ∧
    (e.installed p host).actualBinary = (e.binaries p).digest := by
  have hz := (Assets.zip_is_same_run_tested_package publication.2.2.1 p host).2
  rw [samePackages] at hz
  exact ⟨hz, chain_preserves_tested_binary (candidate.1.chains p host)⟩

end AgentWorkKit.Release.Candidate
