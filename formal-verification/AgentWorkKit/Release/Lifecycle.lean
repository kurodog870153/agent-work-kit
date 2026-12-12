module

public import AgentWorkKit.Release.Assets
public import Cslib.Foundations.Relation.Preserves

@[expose] public section

namespace AgentWorkKit.Release.Lifecycle

open AgentWorkKit.CI

-- release_tag_creation.create_tag; publish-release.yml verifies candidate/content
-- before tag creation and rechecks latest main when creating a previously absent tag.
-- API snapshots are trustworthy observations, not a proof against remote races.
def tagAllowed (expected checkout firstMain secondMain : Nat)
    (existing : Version.TagState) (release : Version.ReleaseState) : Prop :=
  expected ≠ 0 ∧ checkout = expected ∧ firstMain = expected ∧
  (release = .absent ∨ release = .draft) ∧
  match existing with
  | .unknown => False
  | .missing => secondMain = expected
  | .points sha => sha = expected

theorem stale_main_or_checkout_blocks_tag {e c m n : Nat}
    {t : Version.TagState} {r : Version.ReleaseState}
    (bad : c ≠ e ∨ m ≠ e) : ¬ tagAllowed e c m n t r := by
  unfold tagAllowed
  tauto

theorem main_change_before_new_tag_rejected {e c m n : Nat} {r : Version.ReleaseState}
    (bad : n ≠ e) : ¬ tagAllowed e c m n .missing r := by
  unfold tagAllowed
  tauto

def identity (prepublication : Bool) (expected checkout tagCommit latestMain : Nat) : Prop :=
  expected ≠ 0 ∧ checkout = expected ∧ tagCommit = expected ∧
  (prepublication = true → latestMain = expected)

theorem postpublication_identity_survives_newer_main {e c t : Nat}
    (h : e ≠ 0 ∧ c = e ∧ t = e) (m : Nat) : identity false e c t m := by
  simp [identity, h.1, h.2.1, h.2.2]

structure Draft where
  tag : Nat
  commit : Nat
  title : Nat
  notes : Nat
  assets : Finset Assets.Asset
  published : Bool
  prerelease : Bool
  deriving DecidableEq

-- Draft creation permits a subset of assets on an identical unpublished draft,
-- then uploads/clobbers the complete set and verifies again before publication.
def recoverable (tag commit title notes : Nat) (d : Draft) : Prop :=
  d.tag = tag ∧ d.commit = commit ∧ d.title = title ∧ d.notes = notes ∧
  d.assets ⊆ Assets.expected ∧ d.published = false

def draftAllowed (tag commit title notes : Nat) (drafts : List Draft) : Prop :=
  drafts = [] ∨ ∃ d, drafts = [d] ∧ recoverable tag commit title notes d

def refreshed (d : Draft) : Draft := { d with assets := Assets.expected }

theorem changed_or_published_draft_rejected {t c title notes : Nat} {d : Draft}
    (bad : d.tag ≠ t ∨ d.commit ≠ c ∨ d.title ≠ title ∨ d.notes ≠ notes ∨
      ¬ d.assets ⊆ Assets.expected ∨ d.published = true) :
    ¬ recoverable t c title notes d := by
  rcases bad with h | h | h | h | h | h <;> simp_all [recoverable]

theorem ambiguous_drafts_rejected (t c title notes : Nat) (a b : Draft) :
    ¬ draftAllowed t c title notes [a, b] := by simp [draftAllowed]

theorem recovery_preserves_content_and_completes_assets {t c title notes : Nat} {d : Draft}
    (h : recoverable t c title notes d) :
    recoverable t c title notes (refreshed d) ∧ (refreshed d).assets = Assets.expected := by
  simp_all [recoverable, refreshed]

-- Facts are independently supplied by the formal candidate, exact content and
-- signed-asset consumers; failed API/signature/byte checks never supply readiness.
structure Readiness where
  context : Context
  version : Nat
  tag : Nat
  bundle : Assets.Bundle
  content : Content.Prepared
  titleDigest : Nat
  notesDigest : Nat
  latestPublished : Option Nat
  candidateResult : Outcome
  contentResult : Outcome
  tagCommit : Nat
  checkout : Nat
  latestMain : Nat
  immutable : Option Bool

def ready (r : Readiness) (d : Draft) : Prop :=
  r.candidateResult = .passed ∧ r.contentResult = .passed ∧
  Assets.valid r.context r.version r.tag r.bundle ∧
  Content.stable r.content r.tag r.context.commit r.latestPublished r.titleDigest r.notesDigest ∧
  identity true r.context.commit r.checkout r.tagCommit r.latestMain ∧
  r.immutable = some true ∧
  recoverable r.tag r.context.commit r.titleDigest r.notesDigest d ∧
  d.prerelease = false ∧ d.assets = Assets.expected

theorem missing_or_disabled_immutability_blocks_publication {r : Readiness} {d : Draft}
    (bad : r.immutable ≠ some true) : ¬ ready r d := by unfold ready; tauto

theorem any_candidate_or_content_nonpass_blocks_publication {r : Readiness} {d : Draft}
    (bad : r.candidateResult ≠ .passed ∨ r.contentResult ≠ .passed) : ¬ ready r d := by
  unfold ready
  tauto

theorem publication_requires_exact_verified_assets {r : Readiness} {d : Draft}
    (h : ready r d) : Assets.valid r.context r.version r.tag r.bundle ∧
      d.assets = Assets.expected := ⟨h.2.2.1, h.2.2.2.2.2.2.2.2⟩

-- required_checks(version) remains authoritative in the actual reader. The pair
-- token is (check kind, optional asset); no duplicate/missing required success.
structure Check where
  key : Nat × Option Assets.Asset
  outcome : Outcome
  deriving DecidableEq

structure Report where
  stages : List Outcome
  assetMatches : List Bool
  checks : List Check
  deriving DecidableEq

def reportPassed (required : Finset (Nat × Option Assets.Asset)) (r : Report) : Prop :=
  (∀ s ∈ r.stages, s = .passed) ∧
  (∀ a ∈ r.assetMatches, a = true) ∧
  (∀ key ∈ required, (r.checks.map Check.key).count key = 1) ∧
  (∀ c ∈ r.checks, c.outcome = .passed)

theorem missing_duplicate_or_failed_check_rejected {req : Finset (Nat × Option Assets.Asset)}
    {r : Report} (bad : (∃ k ∈ req, (r.checks.map Check.key).count k ≠ 1) ∨
      (∃ c ∈ r.checks, c.outcome ≠ .passed)) : ¬ reportPassed req r := by
  unfold reportPassed
  tauto

theorem unknown_stage_or_tampered_asset_rejected {req : Finset (Nat × Option Assets.Asset)}
    {r : Report} (bad : (∃ s ∈ r.stages, s ≠ .passed) ∨
      (∃ a ∈ r.assetMatches, a ≠ true)) : ¬ reportPassed req r := by
  unfold reportPassed
  tauto

-- Canonical stage and asset expansion comes from the executable definitions.
-- This boundary prevents an empty/self-declared inventory from proving success.
def reportComplete (requiredStages requiredAssets : Nat) (r : Report) : Prop :=
  r.stages.length = requiredStages ∧ r.assetMatches.length = requiredAssets

theorem short_report_rejected {ns na : Nat} {r : Report}
    (bad : r.stages.length ≠ ns ∨ r.assetMatches.length ≠ na) :
    ¬ reportComplete ns na r := by unfold reportComplete; tauto

-- Independent publication and verification states: failures cannot unpublish.
-- No Installer rollback mechanism is imposed on an already public Release.
inductive Publication | absent | draft | published deriving DecidableEq
structure State where
  publication : Publication
  verification : Outcome
  deriving DecidableEq

inductive Step : State → State → Prop
  | draft : Step ⟨.absent, .unavailable⟩ ⟨.draft, .unavailable⟩
  | recover : Step ⟨.draft, .unavailable⟩ ⟨.draft, .unavailable⟩
  | publish (r : Readiness) (d : Draft) (h : ready r d) :
      Step ⟨.draft, .unavailable⟩ ⟨.published, .unavailable⟩
  | beforeFailure (p : Publication) (h : p ≠ .published) :
      Step ⟨p, .unavailable⟩ ⟨p, .failed⟩
  | retryDraft (o : Version.Occupancy) (run attempt commit : Nat)
      (allowed : Version.attemptAllowed o run attempt commit false)
      (later : 1 < attempt) :
      Step ⟨.draft, .failed⟩ ⟨.draft, .unavailable⟩
  | verified (required : Finset (Nat × Option Assets.Asset)) (r : Report)
      (ns na : Nat) (nonempty : required.Nonempty) (stages : 0 < ns) (assets : 0 < na)
      (complete : reportComplete ns na r) (checks : reportPassed required r) :
      Step ⟨.published, .unavailable⟩ ⟨.published, .passed⟩
  | verify (outcome : Outcome) (notPassed : outcome ≠ .passed) :
      Step ⟨.published, .unavailable⟩ ⟨.published, outcome⟩

theorem published_state_never_rolls_back {a b : State} (h : Step a b)
    (hp : a.publication = .published) : b.publication = .published := by
  cases h <;> simp_all

theorem published_history_never_rolls_back :
    Relation.Preserves (Relation.ReflTransGen Step) (fun s => s.publication = .published) :=
  Relation.preserves_reflTransGen_iff.mpr (fun _ _ h => published_state_never_rolls_back h)

theorem published_failure_does_not_mean_absent :
    Step ⟨.published, .unavailable⟩ ⟨.published, .failed⟩ ∧
    (State.mk .published .failed) ≠ ⟨.absent, .failed⟩ := by
  exact ⟨.verify .failed (by decide), by decide⟩

-- Signed-asset bundles must be the exact packages accepted by the base gate.
-- This bridge uses the existing Chain, without inferring validity from a SHA alone.
theorem tested_zip_bytes_preserved {c : Context} {t : Platform → Nat}
    {binary : Binary} {package : Package} {installed : Installed}
    (chain : Chain c t binary package installed) : installed.actualBinary = binary.digest :=
  chain_preserves_tested_binary chain

-- The workflow emits a tag output only after candidate/content checks and the
-- actual API mutation/reuse succeed. A failed mutation cannot leak a success tag.
noncomputable def tagOutput (candidate content mutation : Outcome)
    (expected checkout main recheckedMain : Nat) (existing : Version.TagState)
    (release : Version.ReleaseState) (tag : Nat) : Option Nat := by
  classical
  exact if candidate = .passed ∧ content = .passed ∧ mutation = .passed ∧
      tagAllowed expected checkout main recheckedMain existing release
    then some tag else none

theorem failed_candidate_content_or_mutation_emits_no_tag
    {candidate content mutation : Outcome} (e c m n tag : Nat)
    (existing : Version.TagState) (release : Version.ReleaseState)
    (bad : candidate ≠ .passed ∨ content ≠ .passed ∨ mutation ≠ .passed) :
    tagOutput candidate content mutation e c m n existing release tag = none := by
  rcases bad with h | h | h <;> simp [tagOutput, h]

theorem publication_has_verified_tag_commit {r : Readiness} {d : Draft}
    (h : ready r d) : r.tagCommit = r.context.commit ∧ r.checkout = r.context.commit ∧
      r.latestMain = r.context.commit := by
  have hi := h.2.2.2.2.1
  exact ⟨hi.2.2.1, hi.2.1, hi.2.2.2 rfl⟩

theorem publishing_transition_requires_readiness
    (h : Step ⟨.draft, .unavailable⟩ ⟨.published, .unavailable⟩) :
    ∃ r d, ready r d := by
  cases h with
  | publish r d valid => exact ⟨r, d, valid⟩

theorem verified_transition_requires_complete_report
    (h : Step ⟨.published, .unavailable⟩ ⟨.published, .passed⟩) :
    ∃ required r ns na, required.Nonempty ∧ 0 < ns ∧ 0 < na ∧
      reportComplete ns na r ∧ reportPassed required r := by
  cases h with
  | verified required r ns na hn hs ha hc hp => exact ⟨required, r, ns, na, hn, hs, ha, hc, hp⟩
  | verify outcome bad => exact False.elim (bad rfl)

end AgentWorkKit.Release.Lifecycle
