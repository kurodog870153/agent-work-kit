module

public import AgentWorkKit.Installer.Recovery

@[expose] public section

namespace AgentWorkKit.Installer.Witnesses

open Identity Transaction

-- Concrete instances show that all trust premises can hold together. File
-- observations are computed from the participant payload, not a constant
-- assertion that every possible filesystem is valid.
def desired : Snapshot
  | .work => some 10 | .tooling => some 11 | .shared => some 12
  | .workCli => some 13 | .skillCli => some 14 | .hostWork => some 15
  | .hostTooling => some 16 | .global => none

def observe (snapshot : Snapshot) : State.Observation :=
  {State.witnessObservation with
    pendingTransaction := true
    actual := State.witnessRecord.files.filter (fun f =>
      snapshot (State.witnessComponent f.path) == some f.digest)}

def admission (target : Ownership.Target) : Entry.Admission :=
  ⟨.source, ⟨true, true, false, false⟩, target, .skip, true, true⟩

theorem safe_source_and_package_admission_exist :
    Entry.admissionAllowed (admission .vacant) = true ∧ Entry.admissionAllowed (admission .occupied) = true ∧
    Entry.admissionAllowed ⟨.package, ⟨true, true, true, true⟩, .vacant, .install, true, true⟩ = true := by
  decide

theorem valid_downloader_delegation_exists :
    let identity : Entry.PackageIdentity := ⟨1, .claude, .windowsX64, ⟨2, 3⟩⟩
    Entry.delegate identity ⟨true, true, true, true, identity⟩ ["--base-dir", "custom base"] 17 =
      some (["--base-dir", "custom base"], 17) := by decide

theorem desired_has_all_required_payloads :
    ∀ c ∈ required false, desired c ≠ none := by
  intro c hc
  cases c <;> simp_all [required_exact, desired]

theorem fully_applied_observation_is_consistent (old : Snapshot) (a : Option State.Record) :
    State.Consistent State.witnessRecord
      (observe (applyParts desired {initial old a with phase := .prepared, journal := true}
        (participants false)).actual) State.witnessComponent := by
  refine ⟨rfl, ⟨.refl _, .refl _⟩, by decide, rfl, rfl, rfl, rfl, ?_, ?_, ?_, rfl⟩ <;>
    simp [State.witnessRecord, State.witnessObservation, State.complete, State.witnessComponent,
      required_exact, participants_exact, observe, applyParts, replaceParticipant, participantOf, Contract.resources, desired]

theorem first_install_is_reachable :
    ∃ final, Relation.ReflTransGen
      (Step false desired State.witnessRecord observe State.witnessComponent true)
      (initial (fun _ => none) none) final ∧ final.outcome = .success ∧
      agrees false final.actual desired ∧ final.authority = some State.witnessRecord := by
  exact legal_first_install_and_reinstall_paths false (fun _ => none) desired none
    State.witnessRecord observe State.witnessComponent (admission .vacant)
    (by decide) desired_has_all_required_payloads (by simp [State.witnessRecord]) rfl rfl
    (fully_applied_observation_is_consistent _ _)

theorem reinstall_is_reachable :
    ∃ final, Relation.ReflTransGen
      (Step false desired State.witnessRecord observe State.witnessComponent true)
      (initial desired (some State.witnessRecord)) final ∧ final.outcome = .success ∧
      agrees false final.actual desired ∧ final.authority = some State.witnessRecord := by
  exact legal_first_install_and_reinstall_paths false desired desired (some State.witnessRecord)
    State.witnessRecord observe State.witnessComponent (admission .occupied)
    (by decide) desired_has_all_required_payloads (by simp [State.witnessRecord]) rfl rfl
    (fully_applied_observation_is_consistent _ _)

theorem replacing_occupied_directories_without_state_is_reachable :
    let old : Snapshot := fun _ => some 2
    ∃ final, Relation.ReflTransGen
      (Step false desired State.witnessRecord observe State.witnessComponent true)
      (initial old none) final ∧ final.outcome = .success ∧
      agrees false final.actual desired ∧ final.authority = some State.witnessRecord := by
  exact legal_first_install_and_reinstall_paths false (fun _ => some 2) desired none
    State.witnessRecord observe State.witnessComponent (admission .occupied)
    (by decide) desired_has_all_required_payloads (by simp [State.witnessRecord]) rfl rfl
    (fully_applied_observation_is_consistent _ _)

theorem unchanged_global_can_be_reverified_without_replacement :
    let payload : Snapshot := Function.update desired .global (some 17)
    let record := State.globalWitnessRecord
    let read : Snapshot → State.Observation := fun snapshot =>
      {State.globalWitnessObservation with
        actual := record.files.filter (fun f => snapshot (State.globalWitnessComponent f.path) == some f.digest)}
    ∃ final, Relation.ReflTransGen
      (Step false payload record read State.globalWitnessComponent true)
      (initial payload (some record)) final ∧ final.outcome = .success ∧
      agrees true final.actual payload ∧ final.authority = some record := by
  dsimp only
  apply legal_first_install_and_reinstall_paths false _ _ _ _ _ _
    {admission .occupied with globalAction := .unchanged} (by decide)
  · intro c hc
    cases c <;> simp [desired]
  · intros; rfl
  · rfl
  · rfl
  · refine ⟨rfl, ⟨.refl _, .refl _⟩, by decide, rfl, rfl, rfl, rfl, ?_, ?_, ?_, rfl⟩ <;>
      simp [State.globalWitnessRecord, State.witnessRecord,
        State.complete, State.globalWitnessComponent, State.witnessComponent, required_exact,
        participants_exact, applyParts, replaceParticipant, participantOf, Contract.resources, desired, initial]

-- Internal moves may leave a component absent before its new content is
-- published. The saved transaction survives both failure and interruption.
theorem partial_write_failure_and_interruption_are_reachable :
    let start := initial desired (some State.witnessRecord)
    ∃ failed interrupted,
      Relation.ReflTransGen
        (Step false desired State.witnessRecord observe State.witnessComponent true) start failed ∧
      Relation.ReflTransGen
        (Step false desired State.witnessRecord observe State.witnessComponent true) start interrupted ∧
      failed.actual .work = none ∧ failed.journal = true ∧ failed.outcome = .failed ∧
      interrupted.actual .work = none ∧ interrupted.journal = true ∧
      interrupted.outcome = .interrupted := by
  let start := initial desired (some State.witnessRecord)
  let pf : Machine := {start with phase := .preflight}
  let prepared : Machine := {pf with phase := .prepared, journal := true}
  let moved : Machine :=
    {prepared with phase := .applying, actual := replaceParticipant .root prepared.actual (fun _ => none)}
  let failed : Machine := {moved with outcome := .failed}
  let interrupted : Machine := {moved with outcome := .interrupted}
  have h1 : Step false desired State.witnessRecord observe State.witnessComponent true start pf :=
    .preflight _ rfl rfl rfl (admission .occupied) (by decide) rfl rfl
  have h2 : Step false desired State.witnessRecord observe State.witnessComponent true pf prepared :=
    .prepare _ rfl rfl rfl
  have h3 : Step false desired State.witnessRecord observe State.witnessComponent true prepared moved :=
    .displace _ .root rfl rfl (Or.inl rfl) (by decide) rfl rfl
  have path := (Relation.ReflTransGen.single h1).trans
    ((Relation.ReflTransGen.single h2).trans (Relation.ReflTransGen.single h3))
  exact ⟨failed, interrupted, path.tail (.fail _ rfl rfl), path.tail (.interrupt _ rfl rfl),
    by simp [failed, moved, replaceParticipant, participantOf, Contract.resources], rfl, rfl, by simp [interrupted, moved, replaceParticipant, participantOf, Contract.resources], rfl, rfl⟩

end AgentWorkKit.Installer.Witnesses
