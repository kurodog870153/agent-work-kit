module

public import AgentWorkKit.CI.Evidence

@[expose] public section

namespace AgentWorkKit.CI.Rust

-- strict_validation_evidence.validate_workspace_result / complete_workspace_scope;
-- rust_test_results.parse_junit / parse_doc_results / build_report / enforce_command.
-- This semantic scope follows the executable command's checked flags. It does not
-- interpret argv/JUnit or establish that the Runner executed the recorded command.
structure Scope where
  workspace : Bool
  allTargets : Bool
  allFeatures : Bool
  ignoreDefaultFilter : Bool
  doc : Bool
  noFilters : Bool
  targetChecked : Bool
  deriving DecidableEq, Repr

def Scope.testComplete (s : Scope) : Prop :=
  s.workspace = true ∧ s.allTargets = true ∧ s.allFeatures = true ∧
    s.ignoreDefaultFilter = true ∧ s.noFilters = true ∧ s.targetChecked = true

def Scope.docComplete (s : Scope) : Prop :=
  s.workspace = true ∧ s.doc = true ∧ s.noFilters = true ∧ s.targetChecked = true

structure Test where
  identity : Nat
  outcome : Outcome
  deriving DecidableEq, Repr

structure Docs where
  passed : Nat
  failed : Nat
  ignored : Nat
  deriving DecidableEq, Repr

structure Report where
  origin : Origin
  checkout : Nat
  target : Nat
  tests : List Test
  count : Nat
  passed : Nat
  failed : Nat
  skipped : Nat
  digest : Nat
  docs : Option Docs
  testScope : Scope
  docScope : Scope
  testOutcome : Outcome
  docOutcome : Outcome
  outcome : Outcome
  deriving DecidableEq, Repr

def identifiers (r : Report) : Finset Nat := (r.tests.map Test.identity).toFinset

def outcomes (r : Report) : Finset (Nat × Outcome) :=
  (r.tests.map (fun t => (t.identity, t.outcome))).toFinset

-- The supplied digest function represents the real sorted-ID hash reader.
-- No injectivity assumption: equal hashes alone never establish equal identities.
structure Valid (hash : Finset Nat → Nat) (c : Context) (target : Platform → Nat)
    (r : Report) : Prop where
  origin : r.origin.inContext c
  checkout : r.checkout = c.commit
  targetMatches : r.target = target r.origin.platform
  nonempty : r.tests ≠ []
  unique : (r.tests.map Test.identity).Nodup
  nonblank : ∀ test ∈ r.tests, test.identity ≠ 0
  allPassed : ∀ test ∈ r.tests, test.outcome = .passed
  count : r.count = r.tests.length
  counts : r.passed = r.count ∧ r.failed = 0 ∧ r.skipped = 0
  digest : r.digest = hash (identifiers r)
  docs : ∃ d, r.docs = some d ∧ 0 < d.passed ∧ d.failed = 0 ∧ d.ignored = 0
  testScope : r.testScope.testComplete
  docScope : r.docScope.docComplete
  phases : r.testOutcome = .passed ∧ r.docOutcome = .passed ∧ r.outcome = .passed

def consistent (a b : Report) : Prop :=
  identifiers a = identifiers b ∧ a.count = b.count ∧
    a.passed = b.passed ∧ a.failed = b.failed ∧ a.skipped = b.skipped ∧
    a.digest = b.digest ∧ a.docs = b.docs ∧ outcomes a = outcomes b

theorem empty_report_rejected {hash : Finset Nat → Nat} {c : Context}
    {t : Platform → Nat} {r : Report} (h : r.tests = []) : ¬ Valid hash c t r :=
  fun valid => valid.nonempty h

theorem missing_docs_rejected {hash : Finset Nat → Nat} {c : Context}
    {t : Platform → Nat} {r : Report} (h : r.docs = none) : ¬ Valid hash c t r := by
  intro valid
  obtain ⟨d, hd, _⟩ := valid.docs
  rw [h] at hd
  contradiction

theorem zero_failed_or_ignored_docs_rejected {hash : Finset Nat → Nat} {c : Context}
    {t : Platform → Nat} {r : Report} {d : Docs} (h : r.docs = some d)
    (bad : d.passed = 0 ∨ d.failed ≠ 0 ∨ d.ignored ≠ 0) : ¬ Valid hash c t r := by
  intro valid
  obtain ⟨actual, ha, hp, hf, hi⟩ := valid.docs
  have : actual = d := Option.some.inj (ha.symm.trans h)
  subst actual
  omega

theorem any_nonpassing_test_rejected {hash : Finset Nat → Nat} {c : Context}
    {t : Platform → Nat} {r : Report} {test : Test} (member : test ∈ r.tests)
    (bad : test.outcome ≠ .passed) : ¬ Valid hash c t r :=
  fun valid => bad (valid.allPassed test member)

theorem duplicate_identity_rejected {hash : Finset Nat → Nat} {c : Context}
    {t : Platform → Nat} {r : Report} (bad : ¬ (r.tests.map Test.identity).Nodup) :
    ¬ Valid hash c t r := fun valid => bad valid.unique

theorem count_or_digest_tamper_rejected {hash : Finset Nat → Nat} {c : Context}
    {t : Platform → Nat} {r : Report}
    (bad : r.count ≠ r.tests.length ∨ r.digest ≠ hash (identifiers r) ∨
      r.failed ≠ 0 ∨ r.skipped ≠ 0 ∨ r.passed ≠ r.count) : ¬ Valid hash c t r := by
  intro valid
  rcases valid.counts with ⟨hp, hf, hs⟩
  simp [valid.count, valid.digest, hp, hf, hs] at bad

theorem partial_scope_rejected {hash : Finset Nat → Nat} {c : Context}
    {t : Platform → Nat} {r : Report}
    (bad : r.testScope.noFilters = false ∨ r.testScope.ignoreDefaultFilter = false ∨
      r.testScope.workspace = false ∨ r.docScope.workspace = false) : ¬ Valid hash c t r := by
  intro valid
  have ht := valid.testScope
  have hd := valid.docScope
  simp only [Scope.testComplete, Scope.docComplete] at ht hd
  rcases bad with h | h | h | h <;> simp_all

theorem any_incomplete_scope_rejected {hash : Finset Nat → Nat} {c : Context}
    {t : Platform → Nat} {r : Report}
    (bad : ¬ r.testScope.testComplete ∨ ¬ r.docScope.docComplete) : ¬ Valid hash c t r := by
  intro valid
  rcases bad with bad | bad
  · exact bad valid.testScope
  · exact bad valid.docScope

theorem mismatched_identities_rejected_even_with_equal_digest {a b : Report}
    (bad : identifiers a ≠ identifiers b) : ¬ consistent a b := fun valid => bad valid.1

theorem mismatched_doc_statistics_rejected {a b : Report} (bad : a.docs ≠ b.docs) :
    ¬ consistent a b := fun valid => bad valid.2.2.2.2.2.2.1

-- workflow_summary.normalization.rust.consistency retains trustworthy failed
-- reports and reports common IDs whose outcomes differ, even at equal counts.
theorem different_per_test_outcomes_detected {a b : Report} (bad : outcomes a ≠ outcomes b) :
    ¬ consistent a b := fun valid => bad valid.2.2.2.2.2.2.2

theorem consistency_reflexive (r : Report) : consistent r r := by simp [consistent]

theorem consistency_symmetric {a b : Report} (h : consistent a b) : consistent b a := by
  unfold consistent at *
  tauto

theorem valid_report_has_no_necessary_skip {hash : Finset Nat → Nat} {c : Context}
    {t : Platform → Nat} {r : Report} (h : Valid hash c t r) :
    r.skipped = 0 ∧ ∀ test ∈ r.tests, test.outcome ≠ .skipped := by
  refine ⟨h.counts.2.2, ?_⟩
  intro test member
  rw [h.allPassed test member]
  decide

end AgentWorkKit.CI.Rust
