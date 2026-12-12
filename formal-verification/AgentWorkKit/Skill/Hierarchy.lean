module

public import Mathlib.Data.List.Infix

@[expose] public section

namespace AgentWorkKit.Skill.Hierarchy

-- skill-operations/path.rs: ancestor_chain; Skill architecture §2.4.
-- Segments are parsed path components. Lexical kebab/path checks remain at
-- the checked-reader boundary; no physical tree or YAML parser is recreated.
abbrev Node := List String

def ancestors (node : Node) : List Node := node.inits

theorem ancestor_iff_prefix (parent node : Node) :
    parent ∈ ancestors node ↔ parent <+: node := List.mem_inits _ _

theorem root_is_required (node : Node) : [] ∈ ancestors node := by
  simp [ancestors]

theorem selected_node_is_required (node : Node) : node ∈ ancestors node := by
  simp [ancestors]

theorem root_is_unique (node : Node) (root : node = []) :
    ancestors node = [[]] := by simp [root, ancestors]

theorem unrelated_branch_is_not_inherited (branch node : Node)
    (unrelated : ¬ branch <+: node) : branch ∉ ancestors node := by
  simpa [ancestors] using unrelated

-- discover.rs loads the requested node and only direct child metadata. It
-- does not itself reload the entire ancestor chain; resolve does that.
structure Entry where
  node : Node
  directory : Bool
  referenceDirectory : Bool
  nameValid : Bool
  documentValid : Bool
  deriving DecidableEq, Repr

def direct (parent child : Node) : Bool :=
  decide (∃ segment ∈ child, child = parent ++ [segment])

def candidates (parent : Node) (entries : List Entry) : List Entry :=
  entries.filter fun e => e.directory && !e.referenceDirectory && direct parent e.node

def good (e : Entry) : Bool := e.nameValid && e.documentValid

def nodeKey (e : Entry) : String := String.intercalate "/" e.node

def orderedChildren (parent : Node) (entries : List Entry) : List Entry :=
  ((candidates parent entries).filter good).mergeSort
    (fun a b => decide (nodeKey a ≤ nodeKey b))

theorem ordering_preserves_children (parent : Node) (entries : List Entry) (e : Entry) :
    e ∈ orderedChildren parent entries ↔ e ∈ (candidates parent entries).filter good := by
  simp [orderedChildren]

theorem children_are_sorted (parent : Node) (entries : List Entry) :
    (orderedChildren parent entries).Pairwise
      (fun a b => decide (nodeKey a ≤ nodeKey b) = true) := by
  apply List.pairwise_mergeSort
  · intro a b c hab hbc
    simp only [decide_eq_true_eq] at *
    exact Std.le_trans hab hbc
  · intro a b
    simp only [Bool.or_eq_true, decide_eq_true_eq]
    exact Std.le_total

def discover (currentValid : Bool) (parent : Node) (entries : List Entry) :
    Option (List Entry × List Entry) :=
  if currentValid then
    some (orderedChildren parent entries,
      (candidates parent entries).filter fun e => !good e)
  else none

theorem invalid_current_rejects (parent : Node) (entries : List Entry) :
    discover false parent entries = none := rfl

theorem discovered_iff (parent : Node) (entries : List Entry) (e : Entry) :
    e ∈ ((candidates parent entries).filter good) ↔
      e ∈ entries ∧ e.directory = true ∧ e.referenceDirectory = false ∧
        direct parent e.node = true ∧ good e = true := by
  simp [candidates, Bool.and_eq_true, and_assoc, and_left_comm, and_comm]

theorem bad_sibling_is_reported (parent : Node) (entries : List Entry) (e : Entry)
    (candidate : e ∈ candidates parent entries) (bad : good e = false) :
    e ∈ ((candidates parent entries).filter fun e => !good e) := by
  simp [candidate, bad]

theorem deep_descendant_is_not_read (parent : Node) (entries : List Entry) (e : Entry)
    (deep : direct parent e.node = false) : e ∉ candidates parent entries := by
  simp [candidates, deep]

theorem discovery_positive_and_negative_reachable :
    discover true [] [⟨["task"], true, false, true, true⟩,
      ⟨["bad"], true, false, true, false⟩,
      ⟨["task", "deep"], true, false, true, false⟩] =
    some ([⟨["task"], true, false, true, true⟩],
      [⟨["bad"], true, false, true, false⟩]) := by
  simp [discover, orderedChildren, candidates, good, direct]

end AgentWorkKit.Skill.Hierarchy
