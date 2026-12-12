module

public import AgentWorkKit.Release.Content
public import Mathlib.Data.Finset.Card

@[expose] public section

namespace AgentWorkKit.Release.Assets

open AgentWorkKit.CI

-- publication_checks.expected_assets; publish-release.yml; test_release_package.
-- These are semantic roles, not an independently maintained filename registry.
-- The native expected_assets/version/platform/Host reader binds names to roles.
inductive Asset
  | zip (platform : Platform) (host : Host)
  | downloader (platform : Platform)
  | checksums
  deriving DecidableEq

def expected : Finset Asset :=
  {.zip .macos .codex, .zip .macos .claude, .zip .windows .codex,
   .zip .windows .claude, .downloader .macos, .downloader .windows, .checksums}

theorem expected_roles_are_seven : expected.card = 7 := by decide

theorem every_platform_host_zip_required (p : Platform) (h : Host) : .zip p h ∈ expected := by
  cases p <;> cases h <;> decide

structure Entry where
  asset : Asset
  digest : Nat
  size : Nat
  apiDigest : Option Nat
  apiSize : Nat
  deriving DecidableEq

def exact (es : List Entry) : Prop :=
  (es.map Entry.asset).Nodup ∧ (es.map Entry.asset).toFinset = expected

def apiMatches (e : Entry) : Prop :=
  e.apiSize = e.size ∧ (e.apiDigest = none ∨ e.apiDigest = some e.digest)

theorem duplicate_or_missing_asset_rejected {es : List Entry}
    (h : ¬ (es.map Entry.asset).Nodup ∨ (es.map Entry.asset).toFinset ≠ expected) :
    ¬ exact es := by unfold exact; tauto

theorem optional_api_digest_is_not_required (a : Asset) (d s : Nat) :
    apiMatches ⟨a, d, s, none, s⟩ := by simp [apiMatches]

theorem supplied_bad_digest_or_size_rejected {e : Entry}
    (bad : e.apiSize ≠ e.size ∨ (∃ d, e.apiDigest = some d ∧ d ≠ e.digest)) :
    ¬ apiMatches e := by
  rcases bad with bad | ⟨d, hd, bad⟩
  · exact fun h => bad h.1
  · simp [apiMatches, hd, bad]

-- Reuse the actual CI producer/package identity, never just matching commits.
structure Bundle where
  origin : Origin
  version : Nat
  tag : Nat
  entries : List Entry
  package : Platform → Host → Package
  observedZipDigest : Platform → Host → Nat
  packageAttempt : Platform → Nat
  manifestDigest : Nat
  observedManifest : Nat
  checksumChecked : Bool
  integrityChecked : Asset → Bool
  attestationChecked : Asset → Bool
  signerRepository : Nat
  signerCommit : Nat
  signerMainRef : Bool
  signerWorkflow : Bool
  downloaderTag : Platform → Nat

def valid (c : Context) (version tag : Nat) (b : Bundle) : Prop :=
  b.origin.inContext c ∧ b.version = version ∧ b.tag = tag ∧ exact b.entries ∧
  (∀ e ∈ b.entries, apiMatches e) ∧
  (∀ p h, (b.package p h).origin.inContext c ∧
    (b.package p h).origin.platform = p ∧ (b.package p h).host = h ∧
    (b.package p h).version = version ∧
    (b.package p h).origin.attempt = b.packageAttempt p ∧
    (b.package p h).origin.attempt ≤ b.origin.attempt ∧
    (b.package p h).integrityChecked = true ∧
    b.observedZipDigest p h = (b.package p h).zipDigest ∧
    ∃ e ∈ b.entries, e.asset = .zip p h ∧ e.digest = b.observedZipDigest p h) ∧
  b.manifestDigest = b.observedManifest ∧ b.checksumChecked = true ∧
  (∀ a ∈ expected, b.integrityChecked a = true ∧ b.attestationChecked a = true) ∧
  b.signerRepository = c.repository ∧ b.signerCommit = c.commit ∧
  b.signerMainRef = true ∧ b.signerWorkflow = true ∧
  (∀ p, b.downloaderTag p = tag) ∧
  (∃ e ∈ b.entries, e.asset = .checksums ∧ e.digest = b.manifestDigest)

theorem zip_is_same_run_tested_package {c : Context} {v t : Nat} {b : Bundle}
    (h : valid c v t b) (p : Platform) (host : Host) :
    (b.package p host).origin.inContext c ∧
    b.observedZipDigest p host = (b.package p host).zipDigest := by
  have hp := h.2.2.2.2.2.1 p host
  exact ⟨hp.1, hp.2.2.2.2.2.2.2.1⟩

theorem missing_checksum_rejected {c : Context} {v t : Nat} {b : Bundle}
    (bad : b.checksumChecked = false) : ¬ valid c v t b := by
  simp [valid, bad]

theorem every_asset_requires_attestation {c : Context} {v t : Nat} {b : Bundle}
    (h : valid c v t b) {a : Asset} (ha : a ∈ expected) : b.attestationChecked a = true :=
  (h.2.2.2.2.2.2.2.2.1 a ha).2

theorem wrong_attestation_source_rejected {c : Context} {v t : Nat} {b : Bundle}
    (bad : b.signerRepository ≠ c.repository ∨ b.signerCommit ≠ c.commit ∨
      b.signerMainRef = false ∨ b.signerWorkflow = false) : ¬ valid c v t b := by
  rcases bad with h | h | h | h <;> simp_all [valid]

theorem downloaders_are_bound_to_candidate_tag {c : Context} {v t : Nat} {b : Bundle}
    (h : valid c v t b) (p : Platform) : b.downloaderTag p = t :=
  h.2.2.2.2.2.2.2.2.2.2.2.2.2.1 p

-- Per-asset integrity means the applicable checks: ZIP structure for ZIPs,
-- required checksum/identity for downloader and manifest roles, not ZIP parsing.
-- Actual checksums, ZIP bytes, size, signatures and signer identity are established
-- by native consumers/gh attestation; opaque tokens do not prove cryptography.
end AgentWorkKit.Release.Assets
