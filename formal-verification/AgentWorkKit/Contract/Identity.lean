module

public import Mathlib.Logic.Relation
public import Mathlib.Data.List.Dedup
public import Mathlib.Data.List.Nodup

@[expose] public section
namespace AgentWorkKit.Contract.Identity

-- Sources: model.rs ContractLink::collect; discovery.rs index_object/object_identity;
-- schema/validation.rs check_node. Type/shape identities are opaque, supplied by
-- TypeId/effective schema inspection. No schema generation or alias parser here.
def compatible (links : List (String × Nat)) : Prop :=
  ∀ a ∈ links, ∀ b ∈ links, a.1 = b.1 → a.2 = b.2

noncomputable def collect (links : List (String × Nat)) : Option (List (String × Nat)) := by
  classical
  exact if compatible links then some links.dedup else none

theorem same_type_reusable (id : String) (ty : Nat) :
    collect [(id, ty), (id, ty)] = some [(id, ty)] := by
  simp [collect, compatible]

theorem different_types_same_id_rejected (links : List (String × Nat))
    (a b : String × Nat) (ha : a ∈ links) (hb : b ∈ links)
    (same : a.1 = b.1) (different : a.2 ≠ b.2) : collect links = none := by
  have bad : ¬ compatible links := fun h => different (h a ha b hb same)
  simp [collect, bad]

theorem collection_has_no_duplicates (links result : List (String × Nat))
    (h : collect links = some result) : result.Nodup := by
  classical
  unfold collect at h
  split at h
  · cases h
    exact List.nodup_dedup _
  · contradiction

-- Object names plus opaque effective shape identities determine reuse. Public
-- IDs form an injective assignment; allocation spelling/order is an IO/Rust
-- obligation. This states semantic determinism without copying its allocator.
structure ObjectKey where
  name : String
  shape : Nat
  deriving DecidableEq

structure Assignment where
  id : ObjectKey → String
  unique : Function.Injective id

theorem equivalent_objects_reuse_id (a : Assignment) (x y : ObjectKey) (h : x = y) :
    a.id x = a.id y := congrArg a.id h

theorem colliding_names_different_shapes_separate (a : Assignment) (name : String)
    (x y : Nat) (h : x ≠ y) : a.id ⟨name, x⟩ ≠ a.id ⟨name, y⟩ := by
  intro equal
  exact h (congrArg ObjectKey.shape (a.unique equal))

theorem object_lookup_is_unambiguous (a : Assignment) (x y : ObjectKey)
    (h : a.id x = a.id y) : x = y := a.unique h

-- Both relations are supplied by schema inspection. Alias-only cycles reject;
-- object-property recursion is intentionally independent from alias termination.
def validReferences (known : String → Prop) (aliasEdge objectEdge : String → String → Prop) : Prop :=
  (∀ x y, aliasEdge x y ∨ objectEdge x y → known x ∧ known y) ∧
  ∀ x, ¬ Relation.TransGen aliasEdge x x

theorem unknown_reference_rejected (known : String → Prop)
    (aliasEdge objects : String → String → Prop) (x y : String)
    (edge : aliasEdge x y ∨ objects x y) (unknown : ¬ known y) :
    ¬ validReferences known aliasEdge objects := fun h => unknown ((h.1 x y edge).2)

theorem cyclic_alias_rejected (known : String → Prop)
    (aliasEdge objects : String → String → Prop) (x : String)
    (cycle : Relation.TransGen aliasEdge x x) : ¬ validReferences known aliasEdge objects :=
  fun h => h.2 x cycle

theorem finite_alias_path_resolves_known_target (known : String → Prop)
    (aliasEdge objects : String → String → Prop) (h : validReferences known aliasEdge objects)
    (x y : String) (path : Relation.TransGen aliasEdge x y) : known y := by
  induction path with
  | single edge => exact (h.1 _ _ (.inl edge)).2
  | tail _ edge _ => exact (h.1 _ _ (.inl edge)).2

theorem recursive_objects_are_reachable :
    validReferences (fun _ => True) (fun _ _ => False) (fun x y => x = y) := by
  constructor
  · intros; trivial
  · intro x path
    have impossible : ∀ {x y : String}, Relation.TransGen (fun _ _ : String => False) x y → False := by
      intro x y p
      induction p with
      | single edge => exact edge
      | tail _ edge _ => exact edge
    exact impossible path

-- Known definitions are checked even when unused by any public root.
noncomputable def resolveReference (lookup : String → Option Nat) (id : String) : Option Nat :=
  lookup id

theorem reference_resolution_is_deterministic (lookup : String → Option Nat) (id : String)
    (x y : Nat) (hx : resolveReference lookup id = some x)
    (hy : resolveReference lookup id = some y) : x = y := Option.some.inj (hx.symm.trans hy)

theorem unknown_reference_returns_no_target (lookup : String → Option Nat) (id : String)
    (missing : lookup id = none) : resolveReference lookup id = none := missing

-- Finite semantic alias derivations stop at a concrete definition. This is a
-- relation over an externally supplied alias function, not a schema algorithm.
inductive Resolves (next : String → Option String) : String → String → Prop where
  | terminal {x : String} : next x = none → Resolves next x x
  | step {x y z : String} : next x = some y → Resolves next y z → Resolves next x z

theorem alias_terminal_is_deterministic (next : String → Option String) (x a b : String)
    (first : Resolves next x a) (second : Resolves next x b) : a = b := by
  induction first with
  | terminal hx =>
    cases second with
    | terminal => rfl
    | step hy _ => simp [hx] at hy
  | step hx _ ih =>
    cases second with
    | terminal hy => simp [hy] at hx
    | step hy rest =>
      have eq := Option.some.inj (hx.symm.trans hy)
      subst eq
      exact ih rest

def aliasWitness (id : String) : Option String := if id = "alias" then some "object" else none

theorem finite_alias_resolution_is_reachable : Resolves aliasWitness "alias" "object" := by
  apply Resolves.step (y := "object")
  · simp [aliasWitness]
  · apply Resolves.terminal
    simp [aliasWitness]

-- Fresh-ID insertion preserves a consistent partial Object assignment. The
-- allocator's spelling and ordering are tested in Rust; collision cannot silently
-- overwrite a different key. This gives a construction, not only an assumption
-- of injectivity in Assignment above.
def objectTableValid (table : List (ObjectKey × String)) : Prop :=
  ∀ a ∈ table, ∀ b ∈ table, (a.1 = b.1 ↔ a.2 = b.2)

noncomputable def registerObject (table : List (ObjectKey × String)) (key : ObjectKey)
    (fresh : String) : Option (List (ObjectKey × String)) := by
  classical
  exact if objectTableValid table then
    if ∃ entry ∈ table, entry.1 = key then some table
    else if ∀ entry ∈ table, entry.2 ≠ fresh then some (table ++ [(key, fresh)]) else none
  else none

theorem empty_object_table_is_valid : objectTableValid [] := by simp [objectTableValid]

theorem existing_object_is_reused (table : List (ObjectKey × String)) (key : ObjectKey)
    (fresh : String) (valid : objectTableValid table)
    (present : ∃ entry ∈ table, entry.1 = key) :
    registerObject table key fresh = some table := by
  simp only [registerObject, ite_eq_left valid, ite_eq_left present]

theorem fresh_insertion_preserves_object_identity (table : List (ObjectKey × String))
    (key : ObjectKey) (fresh : String) (valid : objectTableValid table)
    (newKey : ∀ e ∈ table, e.1 ≠ key) (newId : ∀ e ∈ table, e.2 ≠ fresh) :
    objectTableValid (table ++ [(key, fresh)]) := by
  intro a ha b hb
  simp only [List.mem_append, List.mem_singleton] at ha hb
  rcases ha with ha | rfl <;> rcases hb with hb | rfl
  · exact valid a ha b hb
  · exact iff_of_false (newKey a ha) (newId a ha)
  · exact iff_of_false (Ne.symm (newKey b hb)) (Ne.symm (newId b hb))
  · simp

theorem conflicting_object_id_rejected (table : List (ObjectKey × String)) (key : ObjectKey)
    (fresh : String) (valid : objectTableValid table)
    (newKey : ¬ ∃ e ∈ table, e.1 = key) (taken : ¬ ∀ e ∈ table, e.2 ≠ fresh) :
    registerObject table key fresh = none := by
  simp only [registerObject, ite_eq_left valid, ite_eq_right newKey, ite_eq_right taken]

theorem object_registration_is_reachable :
    registerObject [] ⟨"Tree", 0⟩ "Tree" = some [(⟨"Tree", 0⟩, "Tree")] := by
  simp [registerObject, objectTableValid]

-- Discovery sorts source IDs before allocating object names. The supplied
-- ID→effective-source reader and deterministic renderer must remain fixed.
-- Canonicalization therefore removes input enumeration order independently of
-- the particular allocator, without copying its naming algorithm.
def canonicalIds (ids : List String) : List String :=
  ids.mergeSort (fun a b => decide (a ≤ b))

theorem canonical_ids_are_sorted (ids : List String) :
    (canonicalIds ids).Pairwise (fun a b => decide (a ≤ b) = true) := by
  apply List.pairwise_mergeSort
  · intro a b c hab hbc
    simp only [decide_eq_true_eq] at *
    exact Std.le_trans hab hbc
  · intro a b
    simp only [Bool.or_eq_true, decide_eq_true_eq]
    exact Std.le_total

theorem canonical_ids_ignore_enumeration_order (a b : List String) (h : a.Perm b) :
    canonicalIds a = canonicalIds b := by
  apply List.Perm.eq_of_pairwise (le := fun a b => decide (a ≤ b) = true)
  · intro x y _ _ hxy hyx
    simp only [decide_eq_true_eq] at hxy hyx
    exact Std.le_antisymm hxy hyx
  · exact canonical_ids_are_sorted a
  · exact canonical_ids_are_sorted b
  · exact (List.mergeSort_perm _ _).trans (h.trans (List.mergeSort_perm _ _).symm)

theorem deterministic_discovery_ignores_source_permutation {Result : Type}
    (render : List String → Result) (a b : List String) (h : a.Perm b) :
    render (canonicalIds a) = render (canonicalIds b) :=
  congrArg render (canonical_ids_ignore_enumeration_order a b h)

theorem successful_collection_has_consistent_identity (links result : List (String × Nat))
    (h : collect links = some result) : compatible result := by
  classical
  unfold collect at h
  split at h
  next valid =>
    cases h
    intro a ha b hb same
    exact valid a (List.mem_dedup.mp ha) b (List.mem_dedup.mp hb) same
  next => contradiction

theorem successful_object_registration_preserves_identity (table result : List (ObjectKey × String))
    (key : ObjectKey) (fresh : String) (h : registerObject table key fresh = some result) :
    objectTableValid result := by
  classical
  unfold registerObject at h
  split at h
  next valid =>
    split at h
    next => cases h; exact valid
    next missing =>
      split at h
      next freshId =>
        cases h
        apply fresh_insertion_preserves_object_identity table key fresh valid
        · intro e he eq
          exact missing ⟨e, he, eq⟩
        · exact freshId
      next => contradiction
  next => contradiction

end AgentWorkKit.Contract.Identity
