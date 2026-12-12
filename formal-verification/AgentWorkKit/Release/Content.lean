module

public import AgentWorkKit.Release.Version

@[expose] public section

namespace AgentWorkKit.Release.Content

-- release_content.{metadata,resolve,preflight_sources}; publication_checks
-- {published_baseline,release_notes,related_pulls,assemble_notes,verify_content}.
-- Text tokens denote exact normalized content; parser checks meaningful prose,
-- single-line title/version prefix and forbidden generated headings externally.
structure Metadata where
  tag : Nat
  title : Nat
  description : Nat
  titleValid : Bool
  descriptionValid : Bool
  deriving DecidableEq

def resolve (tag : Nat) : Option Metadata → Option Metadata
  | none => none
  | some m => if m.tag = tag ∧ m.titleValid = true ∧ m.descriptionValid = true
      then some m else none

theorem no_pr_fallback (tag : Nat) : resolve tag none = none := rfl

theorem metadata_is_only_authority {t : Nat} {m out : Metadata}
    (h : resolve t (some m) = some out) : out = m ∧ m.tag = t := by
  simp only [resolve] at h
  split at h
  next ok => exact ⟨(Option.some.inj h).symm, ok.1⟩
  next => simp at h

theorem invalid_metadata_rejected {t : Nat} {m : Metadata}
    (bad : m.tag ≠ t ∨ m.titleValid = false ∨ m.descriptionValid = false) :
    resolve t (some m) = none := by
  rcases bad with h | h | h <;> simp [resolve, h]

structure Published where
  tag : Nat
  commit : Nat
  time : Nat
  draft : Bool
  prerelease : Bool
  deriving DecidableEq

def official (p : Published) : Prop := p.draft = false ∧ p.prerelease = false

def officialTags (history : List Published) : Finset Nat :=
  ((history.filter fun p => !p.draft && !p.prerelease).map Published.tag).toFinset

def latest (history : List Published) (chosen : Option Published) : Prop :=
  match chosen with
  | none => ∀ p ∈ history, ¬ official p
  | some p => p ∈ history ∧ official p ∧ ∀ q ∈ history, official q → q.time ≤ p.time

theorem baseline_ignores_drafts_and_prereleases {hs : List Published} {p : Published}
    (h : latest hs (some p)) : p.draft = false ∧ p.prerelease = false := h.2.1

theorem baseline_uses_publication_time {hs : List Published} {p q : Published}
    (h : latest hs (some p)) (hq : q ∈ hs) (ho : official q) : q.time ≤ p.time :=
  h.2.2 q hq ho

-- Git supplies full candidate history and the commits already included at baseline.
-- This set abstraction deliberately does not infer narrative summary coverage.
def included (history prior : Finset Nat) : Finset Nat := history \ prior

def rangeValid (ancestor : Nat → Nat → Prop) (target : Nat)
    (baseline : Option Published) (commits : Finset Nat) : Prop :=
  commits.Nonempty ∧ match baseline with
  | none => True
  | some p => ancestor p.commit target ∧ p.commit ≠ target

theorem failed_version_changes_remain {history prior : Finset Nat} {commit : Nat}
    (h : commit ∈ history) (hn : commit ∉ prior) : commit ∈ included history prior :=
  Finset.mem_sdiff.mpr ⟨h, hn⟩

theorem earlier_published_changes_excluded {history prior : Finset Nat} {c : Nat}
    (h : c ∈ prior) : c ∉ included history prior := by simp [included, h]

theorem initial_release_includes_full_history (h : Finset Nat) : included h ∅ = h := by
  simp [included]

theorem empty_range_rejected (a : Nat → Nat → Prop) (t : Nat) (b : Option Published) :
    ¬ rangeValid a t b ∅ := by simp [rangeValid]

structure Pull where
  number : Nat
  mergeCommit : Nat
  merged : Bool
  main : Bool
  deriving DecidableEq

def related (commits : Finset Nat) (p : Pull) : Prop :=
  p.merged = true ∧ p.main = true ∧ p.mergeCommit ∈ commits

theorem only_merged_main_pulls_in_range {cs : Finset Nat} {p : Pull}
    (h : related cs p) : p.merged = true ∧ p.main = true ∧ p.mergeCommit ∈ cs := h

def metadataAligned (current : Nat) (published files : Finset Nat) : Prop :=
  ∀ t ∈ files, t = current ∨ t ∈ published

theorem unpublished_historical_metadata_rejected {t c : Nat} {p fs : Finset Nat}
    (ht : t ∈ fs) (hc : t ≠ c) (hp : t ∉ p) : ¬ metadataAligned c p fs := by
  intro h
  exact (h t ht).elim hc hp

-- Human review, not the formatter, verifies complete/accurate summary coverage.
def summaryReviewed (effective claimed : Finset Nat) : Prop := claimed = effective

theorem reviewed_summary_has_no_omission_or_unshipped_claim {e c : Finset Nat}
    (h : summaryReviewed e c) : (∀ x ∈ e, x ∈ c) ∧ (∀ x ∈ c, x ∈ e) := by
  subst c
  simp

structure Sections where
  summary : Nat
  generated : Nat
  history : Nat
  changedCount : Nat
  changelogCount : Nat
  generatedHistoryCount : Nat
  summaryGeneratedCount : Nat
  historyItems : List Nat
  generatedItems : List Nat
  summaryItems : Finset Nat
  deriving DecidableEq

def sectionsValid (s : Sections) : Prop :=
  s.changedCount = 1 ∧ s.changelogCount = 1 ∧ s.generatedHistoryCount = 0 ∧
  s.summaryGeneratedCount = 0 ∧ s.historyItems ≠ [] ∧ s.generatedItems.Nodup ∧
  Disjoint s.summaryItems s.generatedItems.toFinset

def assembled (s : Sections) : List Nat := [s.summary, s.generated, s.history]

theorem assembly_preserves_summary_and_order (s : Sections) :
    assembled s = [s.summary, s.generated, s.history] := rfl

theorem duplicate_or_empty_sections_rejected {s : Sections}
    (bad : s.changedCount ≠ 1 ∨ s.changelogCount ≠ 1 ∨ s.historyItems = [] ∨
      ¬ s.generatedItems.Nodup ∨ ¬ Disjoint s.summaryItems s.generatedItems.toFinset) :
    ¬ sectionsValid s := by unfold sectionsValid; tauto

structure Prepared where
  tag : Nat
  commit : Nat
  baseline : Option Nat
  titleDigest : Nat
  notesDigest : Nat
  deriving DecidableEq

def stable (p : Prepared) (tag commit : Nat) (latest : Option Nat) (title notes : Nat) : Prop :=
  p.tag = tag ∧ p.commit = commit ∧ p.baseline = latest ∧
  p.titleDigest = title ∧ p.notesDigest = notes

theorem content_or_baseline_drift_rejected {p : Prepared} {t c td nd : Nat} {b : Option Nat}
    (bad : p.tag ≠ t ∨ p.commit ≠ c ∨ p.baseline ≠ b ∨
      p.titleDigest ≠ td ∨ p.notesDigest ≠ nd) : ¬ stable p t c b td nd := by
  unfold stable
  tauto

-- The semantic preparation operation emits no new output on failed checks.
-- Real filesystem writes/partial IO failures remain covered by implementation tests.
def prepare (valid : Bool) (p : Prepared) : Option Prepared := if valid then some p else none

theorem failed_preparation_emits_no_content (p : Prepared) : prepare false p = none := rfl

theorem nonancestor_or_self_baseline_rejected {ancestor : Nat → Nat → Prop}
    {target : Nat} {p : Published} {cs : Finset Nat}
    (bad : ¬ ancestor p.commit target ∨ p.commit = target) :
    ¬ rangeValid ancestor target (some p) cs := by unfold rangeValid; tauto

-- release-management.md §3: cleanup requires confirmed integration of unpublished
-- prose. Unknown ownership/status is retained; published metadata is never removed.
def cleanupMetadata (files published integrated : Finset Nat) (current : Nat) : Finset Nat :=
  files.filter (fun t => t = current ∨ t ∈ published ∨ t ∉ integrated)

theorem published_or_unconfirmed_metadata_retained {files published integrated : Finset Nat}
    {current t : Nat} (hf : t ∈ files)
    (h : t = current ∨ t ∈ published ∨ t ∉ integrated) :
    t ∈ cleanupMetadata files published integrated current := Finset.mem_filter.mpr ⟨hf, h⟩

theorem only_confirmed_obsolete_metadata_removed {files published integrated : Finset Nat}
    {current t : Nat} (hf : t ∈ files)
    (removed : t ∉ cleanupMetadata files published integrated current) :
    t ≠ current ∧ t ∉ published ∧ t ∈ integrated := by
  simp only [cleanupMetadata, Finset.mem_filter, hf, true_and, not_or, not_not] at removed
  exact ⟨removed.1, removed.2.1, removed.2.2⟩

end AgentWorkKit.Release.Content
