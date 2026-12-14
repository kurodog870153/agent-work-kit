module

public import Init

@[expose] public section

namespace AgentWorkKit.Work.Records

-- work-model/record.rs and work-infrastructure/store.rs
-- (versions_of, read_unlocked, write_unlocked, publish).
-- Payloads are opaque. Filesystem locking, integrity verification and cleanup
-- are outside this model. Each step observes the store under the write lock.
-- The state covers one selected Project Root's store. work-cli/src/lib.rs
-- resolves the root and selects its .work directory. The CLI test
-- project_root_binary_resolves_relative_paths_and_isolates_storage_and_locks
-- checks physical paths and store isolation.
inductive Kind where
  | discussion | correction | task | execution | taskAcceptance | requirementAcceptance
  deriving DecidableEq

structure Key where
  kind : Kind
  id : String
  deriving DecidableEq

structure Reference where
  key : Key
  version : Nat

abbrev Store (Payload : Type) := Key → List Payload

def read {Payload : Type} (store : Store Payload) (ref : Reference) : Option Payload :=
  match ref.version with
  | 0 => none
  | n + 1 => (store ref.key)[n]?

def latest {Payload : Type} (store : Store Payload) (key : Key) : Nat :=
  (store key).length

def append {Payload : Type} (store : Store Payload) (key : Key) (value : Payload) :
    Store Payload :=
  fun other => if other = key then store other ++ [value] else store other

theorem append_latest {Payload : Type} (store : Store Payload) (key : Key)
    (value : Payload) : latest (append store key value) key = latest store key + 1 := by
  simp [latest, append]

theorem append_reads_next {Payload : Type} (store : Store Payload) (key : Key)
    (value : Payload) : read (append store key value) ⟨key, latest store key + 1⟩ =
      some value := by
  change (append store key value key)[(store key).length]? = some value
  rw [append, ite_eq_left rfl, List.getElem?_append_right (Nat.le_refl _)]
  simp

theorem append_preserves_read {Payload : Type} (store : Store Payload) (key : Key)
    (value : Payload) (ref : Reference) (old : Payload) (found : read store ref = some old) :
    read (append store key value) ref = some old := by
  cases ref with
  | mk refKey version =>
    cases version with
    | zero => simp [read] at found
    | succ n =>
      change (store refKey)[n]? = some old at found
      change (append store key value refKey)[n]? = some old
      by_cases same : refKey = key
      · subst refKey
        have inBounds : n < (store key).length := (List.getElem?_eq_some_iff.mp found).1
        rw [append, ite_eq_left rfl, List.getElem?_append_left inBounds]
        exact found
      · simpa [append, same] using found

inductive PublishPoint where
  | beforePublication | afterPublication | confirmed

inductive Outcome where
  | conflict | unpublished | unconfirmed | success
  deriving DecidableEq

structure Write (Payload : Type) where
  ref : Reference
  expectedLatest : Nat
  payload : Payload
  point : PublishPoint

def write {Payload : Type} (store : Store Payload) (request : Write Payload) :
    Outcome × Store Payload :=
  if latest store request.ref.key = request.expectedLatest ∧
      request.ref.version = request.expectedLatest + 1 then
    match request.point with
    | .beforePublication => (.unpublished, store)
    | .afterPublication => (.unconfirmed, append store request.ref.key request.payload)
    | .confirmed => (.success, append store request.ref.key request.payload)
  else (.conflict, store)

theorem write_conflict {Payload : Type} (store : Store Payload) (request : Write Payload)
    (stale : latest store request.ref.key ≠ request.expectedLatest) :
    write store request = (.conflict, store) := by
  simp [write, stale]

theorem write_before_publication {Payload : Type} (store : Store Payload)
    (request : Write Payload) (current : latest store request.ref.key = request.expectedLatest)
    (next : request.ref.version = request.expectedLatest + 1)
    (point : request.point = .beforePublication) :
    write store request = (.unpublished, store) := by
  simp [write, current, next, point]

theorem write_unconfirmed {Payload : Type} (store : Store Payload) (request : Write Payload)
    (current : latest store request.ref.key = request.expectedLatest)
    (next : request.ref.version = request.expectedLatest + 1)
    (point : request.point = .afterPublication) :
    write store request = (.unconfirmed, append store request.ref.key request.payload) := by
  simp [write, current, next, point]

theorem write_confirmed {Payload : Type} (store : Store Payload) (request : Write Payload)
    (current : latest store request.ref.key = request.expectedLatest)
    (next : request.ref.version = request.expectedLatest + 1)
    (point : request.point = .confirmed) :
    write store request = (.success, append store request.ref.key request.payload) := by
  simp [write, current, next, point]

theorem write_preserves_read {Payload : Type} (store : Store Payload) (request : Write Payload)
    (ref : Reference) (old : Payload) (found : read store ref = some old) :
    read (write store request).2 ref = some old := by
  unfold write
  split
  · cases request.point <;> simp [found, append_preserves_read store _ _ ref old found]
  · exact found

def run {Payload : Type} (store : Store Payload) (requests : List (Write Payload)) :
    Store Payload :=
  requests.foldl (fun current request => (write current request).2) store

theorem run_preserves_read {Payload : Type} (requests : List (Write Payload))
    (store : Store Payload) (ref : Reference) (old : Payload) (found : read store ref = some old) :
    read (run store requests) ref = some old := by
  induction requests generalizing store with
  | nil => exact found
  | cons request rest ih =>
    exact ih (write store request).2 (write_preserves_read store request ref old found)

end AgentWorkKit.Work.Records
