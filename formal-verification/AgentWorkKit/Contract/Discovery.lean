module

public import Mathlib.Data.List.Nodup

@[expose] public section
namespace AgentWorkKit.Contract.Discovery

-- Sources: contract-core/{registry,validation,query,model,clap_tree}.rs.
-- Paths and child lists are supplied by the actual domain command declaration;
-- this finite semantic view is not a second command registry or a Clap parser.
structure Command where
  path : String
  children : List String
  links : List String
  argumentNames : List String
  flags : List String
  -- True when every declared argument has at least one flag, for every action.
  argumentFlagsPresent : Bool
  groups : List (List String)
  nameValid : Bool
  deriving DecidableEq

structure Surface where
  commands : List Command
  contracts : List String
  deriving DecidableEq

def commandValid (ids : List String) (c : Command) : Prop :=
  c.nameValid = true ∧ c.argumentNames.Nodup ∧ c.flags.Nodup ∧
  c.argumentFlagsPresent = true ∧
  (∀ group ∈ c.groups, 2 ≤ group.length ∧ ∀ member ∈ group, member ∈ c.argumentNames) ∧
  ∀ id ∈ c.links, id ∈ ids

def valid (s : Surface) : Prop :=
  (s.commands.map Command.path).Nodup ∧ s.contracts.Nodup ∧
  (∀ id ∈ s.contracts, id ≠ "") ∧ ∀ c ∈ s.commands, commandValid s.contracts c

noncomputable def build (s : Surface) : Option Surface := by
  classical
  exact if valid s then some s else none

def leaves (s : Surface) : List Command := s.commands.filter fun c => c.children.isEmpty

def describe (s : Surface) (path : String) : Option Command :=
  (leaves s).find? fun c => c.path == path

theorem build_success_iff (s result : Surface) :
    build s = some result ↔ valid s ∧ result = s := by
  classical
  by_cases h : valid s <;> simp [build, h, eq_comm]

theorem invalid_surface_rejected (s : Surface) (h : ¬ valid s) : build s = none := by
  simp [build, h]

theorem discovery_exactly_executable_leaves (s : Surface) (c : Command) :
    c ∈ leaves s ↔ c ∈ s.commands ∧ c.children = [] := by
  simp [leaves]

theorem command_paths_unique (s : Surface) (h : valid s) :
    (s.commands.map Command.path).Nodup := h.1

theorem contract_ids_unique (s : Surface) (h : valid s) : s.contracts.Nodup := h.2.1

theorem unknown_link_rejects (s : Surface) (c : Command) (hc : c ∈ s.commands)
    (id : String) (linked : id ∈ c.links) (unknown : id ∉ s.contracts) :
    build s = none := by
  apply invalid_surface_rejected
  intro h
  exact unknown ((h.2.2.2 c hc).2.2.2.2.2 id linked)

theorem duplicate_paths_reject (s : Surface) (h : ¬ (s.commands.map Command.path).Nodup) :
    build s = none := invalid_surface_rejected s (fun v => h v.1)

theorem duplicate_contract_ids_reject (s : Surface) (h : ¬ s.contracts.Nodup) :
    build s = none := invalid_surface_rejected s (fun v => h v.2.1)

theorem bad_argument_or_group_rejects (s : Surface) (c : Command)
    (hc : c ∈ s.commands) (bad : ¬ commandValid s.contracts c) : build s = none :=
  invalid_surface_rejected s (fun v => bad (v.2.2.2 c hc))

theorem missing_argument_flag_rejects (s : Surface) (c : Command)
    (hc : c ∈ s.commands) (missing : c.argumentFlagsPresent = false) : build s = none := by
  apply bad_argument_or_group_rejects s c hc
  simp [commandValid, missing]

theorem unknown_or_parent_command_rejected (s : Surface) (path : String)
    (missing : ∀ c ∈ leaves s, c.path ≠ path) : describe s path = none := by
  simp only [describe, List.find?_eq_none]
  intro c hc
  simpa using missing c hc

def exampleLeaf : Command := ⟨"demo read", [], ["request"], ["request"], ["--request"], true, [], true⟩
def exampleParent : Command := ⟨"demo", ["demo read"], [], [], [], true, [], true⟩
def exampleSurface : Surface := ⟨[exampleParent, exampleLeaf], ["request"]⟩

theorem valid_discovery_is_reachable : build exampleSurface = some exampleSurface ∧
    describe exampleSurface "demo read" = some exampleLeaf ∧
    describe exampleSurface "demo" = none ∧ describe exampleSurface "missing" = none := by
  simp [build, valid, commandValid, exampleSurface, exampleParent, exampleLeaf,
    describe, leaves]

end AgentWorkKit.Contract.Discovery
