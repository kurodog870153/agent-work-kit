module

public import AgentWorkKit.Installer.Contract
public import Mathlib.Logic.Function.Basic
public import Mathlib.Data.List.Nodup

@[expose] public section

namespace AgentWorkKit.Installer.Identity

-- ai-maintainer-instructions/release/installer-architecture.md §§2–5; both platforms' preflight,
-- resources and State modules; E2E layout/coexistence/configuration.
-- Base is an opaque identity of a normalized absolute physical path, supplied
-- by the native reader. Equality includes Windows path comparison semantics.
-- No theorem here proves normalization, physical non-aliasing or SHA collision resistance.
inductive Platform where
  | macArm | windowsX64
  deriving DecidableEq, Repr

structure Installation where
  base : Nat
  host : Host
  deriving DecidableEq, Repr

open Component

def required (globalEnabled : Bool) : List Component :=
  (Contract.resources.filter (fun row => globalEnabled || row.scope != "global")).map
    Contract.ResourceRow.component

theorem required_exact (g : Bool) :
    required g = [work, tooling, shared, workCli, skillCli, hostWork, hostTooling] ++
      if g then [global] else [] := by cases g <;> rfl

theorem required_has_no_duplicates (g : Bool) : (required g).Nodup := by
  cases g <;> decide

theorem all_core_participants_required (g : Bool) :
    ∀ c ∈ [work, tooling, shared, workCli, skillCli, hostWork, hostTooling],
      c ∈ required g := by
  intro c hc
  rw [required_exact]
  exact List.mem_append_left _ hc

theorem global_participates_exactly_when_enabled (g : Bool) :
    global ∈ required g ↔ g = true := by cases g <;> simp [required_exact]

-- Resource completeness and directory replacement have different granularity.
def participantOf (component : Component) : Participant :=
  match Contract.resources.find? (fun row => row.component == component) with
  | some row => row.participant
  | none => .root

def participants (globalNeedsCopy : Bool) : List Participant :=
  (Contract.transactions.filter (fun row =>
    row.kind == "participant" && (globalNeedsCopy || row.classification == "directory"))).filterMap
    fun row => match row.name with
      | "root" => some .root
      | "host-work" => some .hostWork
      | "host-tooling" => some .hostTooling
      | "global" => some .global
      | _ => none

theorem participants_exact (copy : Bool) :
    participants copy = [.root, .hostWork, .hostTooling] ++ if copy then [.global] else [] := by
  cases copy <;> rfl

theorem participant_coverage (g : Bool) (c : Component) :
    participantOf c ∈ participants g ↔ c ∈ required g := by
  cases g <;> cases c <;> decide

theorem unchanged_global_is_verified_without_a_write :
    global ∈ required true ∧ participantOf global ∉ participants false := by decide

theorem core_coverage_independent_of_global (managed copy : Bool) (c : Component)
    (core : c ≠ global) : participantOf c ∈ participants copy ∧ c ∈ required managed := by
  cases managed <;> cases copy <;> cases c <;> first | contradiction | decide

-- Logical path addresses; native rendering supplies the actual absolute paths.
inductive Address where
  | root (installation : Installation)
  | resource (installation : Installation) (component : Component)
  | state (installation : Installation)
  | thirdParty (key : Nat)
  deriving DecidableEq, Repr

def entryPaths (i : Installation) (isWork : Bool) : List Address :=
  [.resource i shared, .resource i (if isWork then work else tooling),
   .resource i skillCli, .root i, .state i] ++
    if isWork then [.resource i workCli] else []

theorem entries_share_one_bootstrap (i : Installation) (w : Bool) :
    .resource i shared ∈ entryPaths i w := by cases w <;> simp [entryPaths]

theorem tooling_has_no_work_cli_dependency (i : Installation) :
    .resource i workCli ∉ entryPaths i false := by simp [entryPaths]

theorem entry_cannot_mix_installations (i j : Installation) (w : Bool)
    (c : Component) (h : .resource j c ∈ entryPaths i w) : j = i := by
  cases w <;> simp [entryPaths] at h <;> grind

theorem different_hosts_have_different_roots (b : Nat) :
    Address.root ⟨b, .codex⟩ ≠ .root ⟨b, .claude⟩ := by simp

def owns (i : Installation) : Address → Prop
  | .root j | .resource j _ | .state j => j = i
  | .thirdParty _ => False

instance (i : Installation) (a : Address) : Decidable (owns i a) := by
  cases a <;> simp only [owns] <;> infer_instance

def publish {Payload : Type} (i : Installation) (before desired : Address → Payload) :
    Address → Payload := fun a => if owns i a then desired a else before a

theorem unrelated_installation_is_preserved {Payload : Type} (i j : Installation)
    (before desired : Address → Payload) (different : j ≠ i) (c : Component) :
    publish i before desired (.resource j c) = before (.resource j c) := by
  simp [publish, owns, different]

theorem third_party_is_preserved {Payload : Type} (i : Installation)
    (before desired : Address → Payload) (key : Nat) :
    publish i before desired (.thirdParty key) = before (.thirdParty key) := rfl

theorem reinstalling_identical_resources_is_idempotent {Payload : Type}
    (i : Installation) (before : Address → Payload) : publish i before before = before := by
  funext a
  simp [publish]

theorem publication_is_idempotent {Payload : Type} (i : Installation)
    (before desired : Address → Payload) :
    publish i (publish i before desired) desired = publish i before desired := by
  funext a
  by_cases h : owns i a <;> simp [publish, h]

structure Versions where
  release : Nat
  workspace : Nat
  deriving DecidableEq, Repr

theorem release_and_workspace_versions_are_independent :
    (Versions.mk 1 2).release ≠ (Versions.mk 1 2).workspace := by decide

end AgentWorkKit.Installer.Identity
