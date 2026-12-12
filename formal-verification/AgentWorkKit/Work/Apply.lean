module

public import AgentWorkKit.Work.Records

@[expose] public section

namespace AgentWorkKit.Work.Apply

open Records

-- task/plan.rs (preflight, task_preview_apply);
-- infrastructure/store.rs (checked writes and checked Preview removal).
-- Approval and relevant dependency checks at the lock boundary are modeled
-- by the permit predicate. Events describe the observed publication point.
structure Candidate (Payload : Type) where
  key : Key
  before : Nat
  payload : Payload

def Candidate.reference {Payload : Type} (candidate : Candidate Payload) : Reference :=
  ⟨candidate.key, candidate.before + 1⟩

inductive Compatibility where
  | pending | published | conflict
  deriving DecidableEq

def classify {Payload : Type} [DecidableEq Payload] (store : Store Payload)
    (candidate : Candidate Payload) : Compatibility :=
  if latest store candidate.key = candidate.before then .pending
  else if latest store candidate.key = candidate.reference.version ∧
      read store candidate.reference = some candidate.payload then .published
  else .conflict

theorem classifies_exact_publication {Payload : Type} [DecidableEq Payload]
    (store : Store Payload) (candidate : Candidate Payload)
    (current : latest store candidate.key = candidate.before) :
    classify (append store candidate.key candidate.payload) candidate = .published := by
  simp [classify, Candidate.reference, append_latest, ← current, append_reads_next]

theorem rejects_different_payload {Payload : Type} [DecidableEq Payload]
    (store : Store Payload) (candidate : Candidate Payload)
    (other : Payload) (current : latest store candidate.key = candidate.before)
    (different : other ≠ candidate.payload) :
    classify (append store candidate.key other) candidate = .conflict := by
  simp [classify, Candidate.reference, append_latest, ← current, append_reads_next, different]

structure Entry (Payload : Type) where
  candidate : Candidate Payload
  event : PublishPoint

def publish {Payload : Type} [DecidableEq Payload] (permit : Store Payload → Bool)
    (store : Store Payload) (entry : Entry Payload) : Outcome × Store Payload :=
  if permit store then
    match classify store entry.candidate with
    | .published => (.success, store)
    | .conflict => (.conflict, store)
    | .pending =>
      write store ⟨entry.candidate.reference, entry.candidate.before, entry.candidate.payload,
        entry.event⟩
  else (.conflict, store)

def publishAll {Payload : Type} [DecidableEq Payload] (permit : Store Payload → Bool)
    (store : Store Payload) (entries : List (Entry Payload)) : Outcome × Store Payload :=
  match entries with
  | [] => (.success, store)
  | entry :: rest =>
    let result := publish permit store entry
    if result.1 = .success then publishAll permit result.2 rest else result

structure ApplyResult (Payload : Type) where
  outcome : Outcome
  store : Store Payload
  previewRetained : Bool

def apply {Payload : Type} [DecidableEq Payload] (preflight : Bool)
    (permit cleanupAllowed : Store Payload → Bool) (store : Store Payload)
    (entries : List (Entry Payload)) : ApplyResult Payload :=
  if preflight then
    let result := publishAll permit store entries
    if result.1 = .success then
      if cleanupAllowed result.2 then ⟨.success, result.2, false⟩
      else ⟨.conflict, result.2, true⟩
    else ⟨result.1, result.2, true⟩
  else ⟨.conflict, store, true⟩

theorem cleanup_requires_successful_publication {Payload : Type} [DecidableEq Payload]
    (permit cleanupAllowed : Store Payload → Bool) (store : Store Payload)
    (entries : List (Entry Payload))
    (cleared : (apply true permit cleanupAllowed store entries).previewRetained = false) :
    (publishAll permit store entries).1 = .success ∧
      cleanupAllowed (publishAll permit store entries).2 = true := by
  simpa [apply, apply_ite] using cleared

theorem failed_preflight_preserves_preview_and_history {Payload : Type}
    [DecidableEq Payload] (permit cleanupAllowed : Store Payload → Bool)
    (store : Store Payload) (entries : List (Entry Payload)) :
    apply false permit cleanupAllowed store entries = ⟨.conflict, store, true⟩ := rfl

theorem publish_preserves_read {Payload : Type} [DecidableEq Payload]
    (permit : Store Payload → Bool) (store : Store Payload) (entry : Entry Payload)
    (ref : Reference) (old : Payload) (found : read store ref = some old) :
    read (publish permit store entry).2 ref = some old := by
  unfold publish
  split
  · split
    · exact found
    · exact found
    · exact write_preserves_read store _ ref old found
  · exact found

theorem publish_all_preserves_read {Payload : Type} [DecidableEq Payload]
    (permit : Store Payload → Bool) (entries : List (Entry Payload))
    (store : Store Payload) (ref : Reference) (old : Payload)
    (found : read store ref = some old) :
    read (publishAll permit store entries).2 ref = some old := by
  induction entries generalizing store with
  | nil => exact found
  | cons entry rest ih =>
    unfold publishAll
    dsimp only
    split
    · exact ih _ (publish_preserves_read permit store entry ref old found)
    · exact publish_preserves_read permit store entry ref old found

theorem apply_preserves_read {Payload : Type} [DecidableEq Payload] (preflight : Bool)
    (permit cleanupAllowed : Store Payload → Bool) (store : Store Payload)
    (entries : List (Entry Payload)) (ref : Reference) (old : Payload)
    (found : read store ref = some old) :
    read (apply preflight permit cleanupAllowed store entries).store ref = some old := by
  unfold apply
  split
  · dsimp only
    have preserved := publish_all_preserves_read permit entries store ref old found
    split
    · split <;> exact preserved
    · exact preserved
  · exact found

theorem stopped_publication_retains_preview {Payload : Type} [DecidableEq Payload]
    (permit cleanupAllowed : Store Payload → Bool) (store : Store Payload)
    (entries : List (Entry Payload))
    (stopped : (publishAll permit store entries).1 ≠ .success) :
    apply true permit cleanupAllowed store entries =
      ⟨(publishAll permit store entries).1, (publishAll permit store entries).2, true⟩ := by
  simp [apply, stopped]

theorem retries_do_not_republish_exact_records {Payload : Type} [DecidableEq Payload]
    (permit : Store Payload → Bool) (store : Store Payload) (entry : Entry Payload)
    (permitted : permit store = true)
    (published : classify store entry.candidate = .published) :
    publish permit store entry = (.success, store) := by
  simp [publish, permitted, published]

theorem conflict_cannot_publish {Payload : Type} [DecidableEq Payload]
    (permit : Store Payload → Bool) (store : Store Payload) (entry : Entry Payload)
    (conflict : classify store entry.candidate = .conflict) :
    publish permit store entry = (.conflict, store) := by
  simp [publish, conflict, ite_self]

theorem confirmed_publication_cleans_preview {Payload : Type} [DecidableEq Payload]
    (permit cleanupAllowed : Store Payload → Bool) (store : Store Payload)
    (entries : List (Entry Payload))
    (finished : (publishAll permit store entries).1 = .success)
    (allowed : cleanupAllowed (publishAll permit store entries).2 = true) :
    apply true permit cleanupAllowed store entries =
      ⟨.success, (publishAll permit store entries).2, false⟩ := by
  simp [apply, finished, allowed]

theorem unconfirmed_publication_can_resume :
    let first : Candidate Nat := ⟨⟨.task, "first"⟩, 0, 1⟩
    let second : Candidate Nat := ⟨⟨.task, "second"⟩, 0, 2⟩
    let interrupted := apply true (fun _ => true) (fun _ => true) (fun _ => [])
      [⟨first, .afterPublication⟩, ⟨second, .confirmed⟩]
    let retried := apply true (fun _ => true) (fun _ => true) interrupted.store
      [⟨first, .confirmed⟩, ⟨second, .confirmed⟩]
    interrupted.outcome = .unconfirmed ∧ interrupted.previewRetained = true ∧
      read interrupted.store first.reference = some 1 ∧
      read interrupted.store second.reference = none ∧
      retried.outcome = .success ∧ retried.previewRetained = false ∧
      read retried.store first.reference = some 1 ∧
      read retried.store second.reference = some 2 := by decide

end AgentWorkKit.Work.Apply
