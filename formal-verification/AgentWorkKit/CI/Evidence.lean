module

public import Mathlib.Data.Finset.Basic
public import Mathlib.Data.List.Nodup
public import Mathlib.Tactic.Tauto

@[expose] public section

namespace AgentWorkKit.CI

-- ai-maintainer-instructions/github/actions/validation.md; cli_validation_steps.py
-- validate_binary_identity and workflow_summary/sources/{artifacts,jobs}.py.
-- Tokens denote already parsed identities/digests, not bytes or cryptographic proofs.
-- Native readers establish canonical SHA/Run syntax, safe paths, unique JSON keys,
-- target/platform correspondence and genuine API/artifact provenance.
inductive Platform | macos | windows deriving DecidableEq, Repr
inductive Host | codex | claude deriving DecidableEq, Repr
inductive Outcome | passed | failed | skipped | cancelled | timedOut | unavailable | notApplicable
  deriving DecidableEq, Repr

structure Origin where
  repository : Nat
  run : Nat
  commit : Nat
  platform : Platform
  attempt : Nat
  deriving DecidableEq, Repr

structure Context where
  repository : Nat
  run : Nat
  commit : Nat
  attempt : Nat
  deriving DecidableEq, Repr

def Origin.inContext (o : Origin) (c : Context) : Prop :=
  o.repository = c.repository ∧ o.run = c.run ∧ o.commit = c.commit ∧
    0 < o.attempt ∧ o.attempt ≤ c.attempt

def sameSource (a b : Origin) : Prop :=
  a.repository = b.repository ∧ a.run = b.run ∧ a.commit = b.commit ∧
    a.platform = b.platform

structure Digests where
  work : Nat
  skill : Nat
  deriving DecidableEq, Repr

structure Binary where
  origin : Origin
  target : Nat
  checkout : Nat
  digest : Digests
  environmentChecked : Bool
  simulationChecked : Bool
  outcome : Outcome
  deriving DecidableEq, Repr

def Binary.valid (b : Binary) (c : Context) (target : Platform → Nat) : Prop :=
  b.origin.inContext c ∧ b.target = target b.origin.platform ∧
    b.checkout = c.commit ∧ b.environmentChecked = true ∧
    b.simulationChecked = true ∧ b.outcome = .passed

-- A Package record binds its exact producer; an Installed record additionally
-- binds the exact ZIP/version/Host and the digests actually observed after install.
-- release_package_integrity.verify_binary_identity and strict_validation_evidence.validate_evidence.
structure Package where
  origin : Origin
  producer : Origin
  host : Host
  target : Nat
  version : Nat
  zipName : Nat
  zipDigest : Nat
  binary : Digests
  integrityChecked : Bool
  deriving DecidableEq, Repr

structure Installed where
  package : Package
  actualBinary : Digests
  simulationBinary : Digests
  simulationProducer : Origin
  simulationChecked : Bool
  outcome : Outcome
  deriving DecidableEq, Repr

structure Chain (c : Context) (target : Platform → Nat) (b : Binary)
    (p : Package) (i : Installed) : Prop where
  binary : b.valid c target
  packageContext : p.origin.inContext c
  source : sameSource b.origin p.origin
  producer : p.producer = b.origin
  ordering : b.origin.attempt ≤ p.origin.attempt
  targetMatches : p.target = b.target
  packagedBytes : p.binary = b.digest
  integrity : p.integrityChecked = true
  exactPackage : i.package = p
  installedBytes : i.actualBinary = p.binary
  simulatedBytes : i.simulationBinary = b.digest
  simulationProducer : i.simulationProducer = b.origin
  simulation : i.simulationChecked = true
  passed : i.outcome = .passed

theorem chain_preserves_tested_binary {c : Context} {t : Platform → Nat}
    {b : Binary} {p : Package} {i : Installed} (h : Chain c t b p i) :
    i.actualBinary = b.digest := h.installedBytes.trans h.packagedBytes

theorem chain_preserves_run_commit_platform {c : Context} {t : Platform → Nat}
    {b : Binary} {p : Package} {i : Installed} (h : Chain c t b p i) :
    sameSource b.origin i.package.origin := by rw [h.exactPackage]; exact h.source

theorem wrong_producer_rejected {c : Context} {t : Platform → Nat}
    {b : Binary} {p : Package} {i : Installed} (h : p.producer ≠ b.origin) :
    ¬ Chain c t b p i := fun valid => h valid.producer

theorem changed_installed_bytes_rejected {c : Context} {t : Platform → Nat}
    {b : Binary} {p : Package} {i : Installed} (h : i.actualBinary ≠ b.digest) :
    ¬ Chain c t b p i := fun valid => h (chain_preserves_tested_binary valid)

theorem wrong_zip_or_host_rejected {c : Context} {t : Platform → Nat}
    {b : Binary} {p : Package} {i : Installed}
    (h : i.package.zipName ≠ p.zipName ∨ i.package.zipDigest ≠ p.zipDigest ∨
      i.package.host ≠ p.host ∨ i.package.version ≠ p.version) : ¬ Chain c t b p i := by
  intro valid
  rw [valid.exactPackage] at h
  simp at h

theorem future_or_cross_run_source_rejected {o : Origin} {c : Context}
    (h : o.attempt > c.attempt ∨ o.run ≠ c.run ∨ o.repository ≠ c.repository ∨
      o.commit ≠ c.commit ∨ o.attempt = 0) : ¬ o.inContext c := by
  unfold Origin.inContext
  omega

theorem validated_binary_needs_simulation {b : Binary} {c : Context} {t : Platform → Nat}
    (h : b.simulationChecked = false) : ¬ b.valid c t := by
  simp [Binary.valid, h]

-- Native Core's only environment exception is one exact cross-volume result.
-- package_validation_results.cross_volume_outcome / validate_native_core_record;
-- duplicate/missing/other SKIP/FAIL lines cannot be converted into this result.
inductive RecoveryResult | passed | noSeparateHomeVolume | invalid
  deriving DecidableEq, Repr

def nativeAccepted (exitCode : Nat) (results : List RecoveryResult) : Prop :=
  exitCode = 0 ∧ (results = [.passed] ∨ results = [.noSeparateHomeVolume])

theorem native_exception_is_unique {code : Nat} {rs : List RecoveryResult}
    (h : nativeAccepted code rs) : rs.length = 1 := by
  rcases h.2 with h | h <;> simp [h]

theorem failed_core_cannot_use_exception {code : Nat} (h : code ≠ 0) :
    ¬ nativeAccepted code [.noSeparateHomeVolume] := fun valid => h valid.1

theorem missing_or_duplicate_recovery_rejected (r s : RecoveryResult) :
    ¬ nativeAccepted 0 [] ∧ ¬ nativeAccepted 0 [r, s] := by simp [nativeAccepted]

theorem only_environment_exception_passes :
    nativeAccepted 0 [.passed] ∧ nativeAccepted 0 [.noSeparateHomeVolume] ∧
      ¬ nativeAccepted 0 [.invalid] := by simp [nativeAccepted]

end AgentWorkKit.CI
