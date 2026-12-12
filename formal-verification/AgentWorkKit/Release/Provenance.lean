module

public import AgentWorkKit.Release.Lifecycle
public import AgentWorkKit.CI.Provenance

@[expose] public section

namespace AgentWorkKit.Release.Provenance

open AgentWorkKit.CI

-- workflow_summary/sources/publication.{signed_checksums,release_content,
-- release_verification,observed_release_verification}; test_provenance's signed
-- manifest, terminal-key and forwarded-attempt integration cases.
structure Evidence where
  signed : Origin
  content : Origin
  verification : Origin
  package : Platform → Origin
  consumedSigned : Option Nat
  consumedContent : Option Nat
  consumedPackages : Platform → Option Nat
  signedDigest : Nat
  consumedDigest : Nat
  signedAssets : Assets.Asset → Nat
  originalZip : Platform → Host → Nat
  reportAssets : Assets.Asset → Option Nat
  reportChecks : List (Assets.Asset × Nat)

def valid (c : Context) (e : Evidence) : Prop :=
  e.signed.inContext c ∧ e.content.inContext c ∧ e.verification.inContext c ∧
  e.consumedSigned = some e.signed.attempt ∧ e.consumedContent = some e.content.attempt ∧
  e.signed.attempt ≤ e.verification.attempt ∧ e.signedDigest = e.consumedDigest ∧
  (∀ p, (e.package p).inContext c ∧ (e.package p).platform = p ∧
    e.consumedPackages p = some (e.package p).attempt ∧
    (e.package p).attempt ≤ e.signed.attempt) ∧
  (∀ p h, e.signedAssets (.zip p h) = e.originalZip p h) ∧
  (∀ a ∈ Assets.expected, e.reportAssets a = some (e.signedAssets a)) ∧
  (∀ pair ∈ e.reportChecks, pair.1 ∈ Assets.expected ∧ pair.2 = e.signedAssets pair.1)

theorem absent_forwarding_cannot_guess_latest {c : Context} {e : Evidence}
    (bad : e.consumedSigned = none ∨ e.consumedContent = none ∨
      ∃ p, e.consumedPackages p = none) : ¬ valid c e := by
  intro h
  rcases bad with b | b | ⟨p, b⟩
  · simp [valid, b] at h
  · simp [valid, b] at h
  · have hp := (h.2.2.2.2.2.2.2.1 p).2.2.1
    rw [b] at hp
    contradiction

theorem future_package_cannot_feed_signed_assets {c : Context} {e : Evidence}
    (h : valid c e) (p : Platform) : (e.package p).attempt ≤ e.signed.attempt :=
  (h.2.2.2.2.2.2.2.1 p).2.2.2

theorem changed_original_zip_or_report_rejected {c : Context} {e : Evidence}
    (bad : (∃ p h, e.signedAssets (.zip p h) ≠ e.originalZip p h) ∨
      (∃ a ∈ Assets.expected, e.reportAssets a ≠ some (e.signedAssets a)) ∨
      (∃ pair ∈ e.reportChecks, pair.2 ≠ e.signedAssets pair.1)) : ¬ valid c e := by
  intro h
  rcases bad with ⟨p, host, bad⟩ | ⟨a, ha, bad⟩ | ⟨pair, hp, bad⟩
  · exact bad (h.2.2.2.2.2.2.2.2.1 p host)
  · exact bad (h.2.2.2.2.2.2.2.2.2.1 a ha)
  · exact bad (h.2.2.2.2.2.2.2.2.2.2 pair hp).2

def actualTag (candidate : Nat) (tagCreated releaseConfirmed : Bool) : Option Nat :=
  if tagCreated || releaseConfirmed then some candidate else none

theorem expected_tag_alone_does_not_prove_creation (t : Nat) :
    actualTag t false false = none := rfl

-- API false/unknown and invisible Draft behavior is already modeled in CI.Summary;
-- these release-specific records bind the displayed expected digests to consumption.
end AgentWorkKit.Release.Provenance
