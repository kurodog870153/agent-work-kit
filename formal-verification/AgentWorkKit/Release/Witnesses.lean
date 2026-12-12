module

public import AgentWorkKit.Release.Candidate
public import AgentWorkKit.Release.Provenance
public import AgentWorkKit.CI.Witnesses

@[expose] public section

namespace AgentWorkKit.Release.Witnesses

open AgentWorkKit.CI

-- Synthetic independent records demonstrate nonempty permitted paths. They are
-- neither a release/test registry nor evidence of a real publication or signature.
def entry (a : Assets.Asset) : Assets.Entry := ⟨a, 8, 1, none, 1⟩
def entries : List Assets.Entry :=
  [entry (.zip .macos .codex), entry (.zip .macos .claude),
   entry (.zip .windows .codex), entry (.zip .windows .claude),
   entry (.downloader .macos), entry (.downloader .windows), entry .checksums]

def bundle : Assets.Bundle :=
  ⟨CI.Witnesses.origin .macos 2, 6, 60, entries, CI.Witnesses.package, fun _ _ => 8,
    fun _ => 2, 8, 8, true, fun _ => true, fun _ => true, 1, 3, true, true, fun _ => 60⟩

theorem verified_assets_reachable : Assets.valid CI.Witnesses.context 6 60 bundle := by
  refine ⟨?_, rfl, rfl, ?_, ?_, ?_, rfl, rfl, ?_, rfl, rfl, rfl, rfl, (fun _ => rfl), ?_⟩
  · simp [bundle, Origin.inContext, CI.Witnesses.context, CI.Witnesses.origin]
  · simp [bundle, Assets.exact, entries, entry, Assets.expected]
  · intro e he
    simp only [bundle, entries, List.mem_cons] at he
    rcases he with h | h | h | h | h | h | h | h <;>
      simp_all [entry, Assets.apiMatches]
  · intro p h
    cases p <;> cases h <;>
      simp [bundle, CI.Witnesses.package, CI.Witnesses.origin, CI.Witnesses.context,
        Origin.inContext, entries, entry]
  · intro a ha
    exact ⟨rfl, rfl⟩
  · exact ⟨entry .checksums, by simp [bundle, entries], rfl, rfl⟩

def candidateInput : Candidate.Inputs Nat :=
  ⟨.push 1 3 true, CI.Witnesses.context, 3, 6, 5, 17, [], ∅, true, true,
    some ⟨60, 8, 8, true, true⟩, 60, ⟨[2], .absent, .missing⟩,
    some false, some false, [], none, {60}, ∅, ∅, 4⟩

theorem full_candidate_with_independent_workspace_reachable :
    Candidate.accepted (fun a b => a < b) candidateInput CI.Witnesses.target
      CI.Witnesses.hash CI.Witnesses.required (fun _ => .passed) CI.Witnesses.evidence := by
  refine ⟨CI.Witnesses.full_gate_success_is_reachable, ?_⟩
  simp [Candidate.valid, candidateInput, Version.context, Version.candidate,
    Version.workspace, Content.resolve, Content.latest, Content.officialTags, Content.metadataAligned,
    Version.attemptAllowed, CI.Witnesses.context]

def draft : Lifecycle.Draft := ⟨60, 3, 8, 8, Assets.expected, false, false⟩
def readiness : Lifecycle.Readiness :=
  ⟨CI.Witnesses.context, 6, 60, bundle, ⟨60, 3, none, 8, 8⟩,
    8, 8, none, .passed, .passed, 3, 3, 3, some true⟩

theorem publication_readiness_reachable : Lifecycle.ready readiness draft := by
  refine ⟨rfl, rfl, verified_assets_reachable, ?_, ?_, rfl, ?_, rfl, rfl⟩
  · simp [readiness, Content.stable, CI.Witnesses.context]
  · simp [readiness, Lifecycle.identity, CI.Witnesses.context]
  · simp [readiness, draft, Lifecycle.recoverable, CI.Witnesses.context]

theorem publication_and_postpublish_failure_reachable :
    Relation.ReflTransGen Lifecycle.Step ⟨.absent, .unavailable⟩ ⟨.published, .failed⟩ := by
  exact ((Relation.ReflTransGen.single .draft).trans
    (Relation.ReflTransGen.single (.publish readiness draft publication_readiness_reachable))).trans
    (Relation.ReflTransGen.single (.verify .failed (by decide)))

theorem recover_partial_draft_without_changing_prose :
    let partialDraft := {draft with assets := ∅}
    Lifecycle.recoverable 60 3 8 8 partialDraft ∧
    (Lifecycle.refreshed partialDraft).assets = Assets.expected := by
  simp [draft, Lifecycle.recoverable, Lifecycle.refreshed]

theorem failure_before_publish_remains_unpublished :
    Lifecycle.Step ⟨.draft, .unavailable⟩ ⟨.draft, .failed⟩ :=
  .beforeFailure .draft (by decide)

theorem same_run_old_producer_is_accepted :
    (bundle.package .macos .codex).producer.attempt = 1 ∧
    bundle.origin.attempt = 2 ∧
    Chain CI.Witnesses.context CI.Witnesses.target (CI.Witnesses.binary .macos)
      (bundle.package .macos .codex) (CI.Witnesses.installed .macos .codex) :=
  ⟨rfl, rfl, CI.Witnesses.binary_to_installed_chain_reachable _ _⟩

theorem invalid_assets_cannot_publish :
    ¬ Lifecycle.ready {readiness with bundle := {bundle with checksumChecked := false}} draft := by
  intro h
  exact Assets.missing_checksum_rejected rfl h.2.2.1

theorem empty_and_duplicate_required_checks_fail :
    let key : Nat × Option Assets.Asset := (1, some .checksums)
    ¬ Lifecycle.reportPassed {key} ⟨[.passed], [true], []⟩ ∧
    ¬ Lifecycle.reportPassed {key} ⟨[.passed], [true], [⟨key, .passed⟩, ⟨key, .passed⟩]⟩ := by
  simp [Lifecycle.reportPassed]

noncomputable def successfulReport (required : Finset (Nat × Option Assets.Asset)) :
    Lifecycle.Report :=
  ⟨List.replicate 6 .passed, List.replicate 7 true,
    required.toList.map (fun key => ⟨key, .passed⟩)⟩

theorem full_report_for_any_authoritative_inventory
    (required : Finset (Nat × Option Assets.Asset)) :
    Lifecycle.reportPassed required (successfulReport required) ∧
    Lifecycle.reportComplete 6 7 (successfulReport required) := by
  constructor
  · refine ⟨?_, ?_, ?_, ?_⟩
    · simp [successfulReport]
    · simp [successfulReport]
    · intro key hk
      simpa [successfulReport, List.map_map, Function.comp_def] using
        List.count_eq_one_of_mem required.nodup_toList (Finset.mem_toList.mpr hk)
    · intro c hc
      obtain ⟨key, _, rfl⟩ := List.mem_map.mp hc
      rfl
  · simp [Lifecycle.reportComplete, successfulReport]

theorem successful_postpublication_is_reachable
    (required : Finset (Nat × Option Assets.Asset)) (hn : required.Nonempty) :
    Lifecycle.Step ⟨.published, .unavailable⟩ ⟨.published, .passed⟩ :=
  .verified required (successfulReport required) 6 7 hn (by decide) (by decide)
    (full_report_for_any_authoritative_inventory required).2
    (full_report_for_any_authoritative_inventory required).1

theorem failed_draft_can_retry_in_same_run :
    Lifecycle.Step ⟨.draft, .failed⟩ ⟨.draft, .unavailable⟩ :=
  .retryDraft ⟨[42], .draft, .points 3⟩ 42 2 3
    (by simp [Version.attemptAllowed]) (by decide)

theorem matching_tag_reuse_is_reachable :
    Lifecycle.tagOutput .passed .passed .passed 3 3 3 9 (.points 3) .draft 60 = some 60 := by
  simp [Lifecycle.tagOutput, Lifecycle.tagAllowed]

def publicationEvidence : Provenance.Evidence :=
  ⟨CI.Witnesses.origin .macos 2, CI.Witnesses.origin .macos 1,
    CI.Witnesses.origin .macos 3, fun p => CI.Witnesses.origin p 1,
    some 2, some 1, fun _ => some 1, 8, 8, fun _ => 8, fun _ _ => 8,
    fun _ => some 8, [(.checksums, 8)]⟩

theorem earlier_content_and_packages_feed_later_verification :
    Provenance.valid {CI.Witnesses.context with attempt := 3} publicationEvidence := by
  simp [Provenance.valid, publicationEvidence, CI.Witnesses.origin,
    CI.Witnesses.context, Origin.inContext, Assets.expected]

theorem report_digest_conflict_rejected :
    ¬ Provenance.valid {CI.Witnesses.context with attempt := 3}
      {publicationEvidence with reportAssets := fun _ => some 9} := by
  apply Provenance.changed_original_zip_or_report_rejected
  exact Or.inr (Or.inl ⟨.checksums, by simp [Assets.expected], by decide⟩)

theorem valid_pr_fixed_base_and_head_reachable :
    Version.context (fun a b => a < b) 3 3 (.pull 1 2 true true) := by
  simp [Version.context]

end AgentWorkKit.Release.Witnesses
