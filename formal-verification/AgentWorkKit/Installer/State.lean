module

public import AgentWorkKit.Installer.Entry

@[expose] public section

namespace AgentWorkKit.Installer.State

open Identity Entry

-- os-scripts/{mac,windows}/installer/{state,target,install/resources}; E2E verification and
-- host_simulation/installed_entry.py. This is a semantic view after native
-- strict JSON/path/type checks. Language values are decoded Unicode scalar sequences.
-- readFacts covers decoded duplicates, absolute
-- normalized base, version/status, legal paths/hash and Global consistency.
-- Pretty JSON/UTF-8/LF and physical equality stay native test responsibilities.
structure Record where
  installation : Installation
  versions : Versions
  globalEnabled : Bool
  responseLanguage : List Nat
  files : List File
  deriving DecidableEq, Repr

structure Observation where
  target : Installation
  versions : Versions
  actual : List File
  globalLanguage : Option (List Nat)
  readFacts : Bool
  physicalSafe : Bool
  entryPathsMatch : Bool
  pendingTransaction : Bool
  rootFields : List String
  fileFields : List String
  deriving DecidableEq, Repr

-- Native JSON checks establish readFacts. These predicates constrain the
-- accepted keys and normalized string independently of JSON tokenization.
def fieldNames (kind : String) : List String :=
  (Contract.state.filter (fun row => row.kind == kind)).map Contract.StateRow.name

def schemaMatches (root file : List String) : Prop :=
  root.Perm (fieldNames "root-field") ∧ file.Perm (fieldNames "file-field")

theorem missing_language_is_rejected (root file : List String)
    (missing : "response_language" ∉ root) : ¬schemaMatches root file := by
  intro h
  exact missing (h.1.mem_iff.mpr (by decide))

def inRange (kind : String) (code : Nat) : Bool :=
  Contract.languageRanges.any fun row => row.kind == kind && row.first ≤ code && code ≤ row.last

def utf8Length (codes : List Nat) : Nat :=
  codes.foldl (fun n c => n + (if c < 128 then 1 else if c < 2048 then 2
    else if c < 65536 then 3 else 4)) 0

def normalizedLanguage (codes : List Nat) : Bool :=
  !codes.isEmpty && utf8Length codes ≤ Contract.languageLimit &&
    !codes.any (inRange "language-reject") &&
    !(codes.head?.any (inRange "language-trim")) &&
    !(codes.getLast?.any (inRange "language-trim")) &&
    (codes.map (fun c => if 65 ≤ c && c ≤ 90 then c + 32 else c) != [97, 117, 116, 111] ||
      codes == [97, 117, 116, 111])

theorem language_boundaries :
    normalizedLanguage [97, 117, 116, 111] = true ∧
    normalizedLanguage [65, 85, 84, 79] = false ∧
    normalizedLanguage [32, 65] = false ∧ normalizedLanguage [65, 10, 66] = false ∧
    normalizedLanguage [26085, 26412, 35486] = true ∧ normalizedLanguage [] = false := by decide

theorem oversized_language_rejects (codes : List Nat)
    (oversized : Contract.languageLimit < utf8Length codes) : normalizedLanguage codes = false := by
  simp [normalizedLanguage, Nat.not_le.mpr oversized]

theorem control_characters_reject (codes : List Nat)
    (invalid : codes.any (inRange "language-reject") = true) : normalizedLanguage codes = false := by
  simp [normalizedLanguage, invalid]

def complete (g : Bool) (component : Nat → Component) (files : List File) : Prop :=
  (∀ c ∈ required g, ∃ f ∈ files, component f.path = c) ∧
    (∀ f ∈ files, component f.path ∈ required g) ∧
    (files.filter (fun f => component f.path == .global)).length = if g then 1 else 0

-- Publication consistency is distinct from consumer usability. A residual
-- committed transaction with failed cleanup retains evidence and is unusable.
structure Consistent (r : Record) (o : Observation) (component : Nat → Component) : Prop where
  reader : o.readFacts = true
  schema : schemaMatches o.rootFields o.fileFields
  normalized : normalizedLanguage r.responseLanguage = true
  physical : o.physicalSafe = true
  entries : o.entryPathsMatch = true
  identity : r.installation = o.target
  versions : r.versions = o.versions
  unique : (r.files.map File.path).Nodup
  actual : r.files.Perm o.actual
  participants : complete r.globalEnabled component r.files
  language : o.globalLanguage = if r.globalEnabled then some r.responseLanguage else none

def valid (r : Record) (o : Observation) (component : Nat → Component) : Prop :=
  Consistent r o component ∧ o.pendingTransaction = false

noncomputable def inspect (r : Record) (o : Observation) (component : Nat → Component) :
    Option Record := by
  classical
  exact if valid r o component then some r else none

theorem inspect_success_iff (r : Record) (o : Observation) (c : Nat → Component) :
    inspect r o c = some r ↔ valid r o c := by
  classical
  simp [inspect]

theorem state_existence_does_not_establish_validity (r : Record) (o : Observation)
    (c : Nat → Component) (bad : ¬valid r o c) : inspect r o c = none := by
  classical
  simp [inspect, bad]

theorem wrong_installation_rejects (r : Record) (o : Observation) (c : Nat → Component)
    (bad : r.installation ≠ o.target) : inspect r o c = none := by
  apply state_existence_does_not_establish_validity
  exact fun h => bad h.1.identity

theorem mixed_versions_reject (r : Record) (o : Observation) (c : Nat → Component)
    (bad : r.versions ≠ o.versions) : inspect r o c = none := by
  apply state_existence_does_not_establish_validity
  exact fun h => bad h.1.versions

theorem pending_transaction_is_not_valid_installation (r : Record) (o : Observation)
    (c : Nat → Component) (h : o.pendingTransaction = true) : inspect r o c = none := by
  apply state_existence_does_not_establish_validity
  intro v
  have pending := v.2
  simp [h] at pending

theorem consistent_publication_can_still_be_unusable (r : Record) (o : Observation)
    (c : Nat → Component) (consistent : Consistent r o c)
    (pending : o.pendingTransaction = true) : Consistent r o c ∧ ¬valid r o c := by
  refine ⟨consistent, ?_⟩
  intro v
  have clear := v.2
  simp [pending] at clear

theorem invalid_language_cannot_be_used (r : Record) (o : Observation)
    (c : Nat → Component) (bad : normalizedLanguage r.responseLanguage = false) :
    inspect r o c = none := by
  apply state_existence_does_not_establish_validity
  intro h
  exact Bool.false_ne_true (bad.symm.trans h.1.normalized)

theorem missing_or_tampered_actual_resources_reject (r : Record) (o : Observation)
    (c : Nat → Component) (bad : ¬r.files.Perm o.actual) : inspect r o c = none := by
  apply state_existence_does_not_establish_validity
  exact fun h => bad h.1.actual

theorem invalid_reader_or_unsafe_entry_rejects (r : Record) (o : Observation)
    (c : Nat → Component)
    (bad : o.readFacts = false ∨ o.physicalSafe = false ∨ o.entryPathsMatch = false) :
    inspect r o c = none := by
  apply state_existence_does_not_establish_validity
  intro h
  have reader := h.1.reader
  have physical := h.1.physical
  have entries := h.1.entries
  rcases bad with b | b | b <;> simp_all

theorem success_links_state_to_exact_resources (r : Record) (o : Observation)
    (c : Nat → Component) (h : valid r o c) :
    r.installation = o.target ∧ r.versions = o.versions ∧ r.files.Perm o.actual :=
  ⟨h.1.identity, h.1.versions, h.1.actual⟩

theorem success_covers_every_required_participant (r : Record) (o : Observation)
    (c : Nat → Component) (h : valid r o c) (part : Component)
    (hp : part ∈ required r.globalEnabled) : ∃ f ∈ o.actual, c f.path = part := by
  obtain ⟨f, hf, hc⟩ := h.1.participants.1 part hp
  exact ⟨f, h.1.actual.mem_iff.mp hf, hc⟩

theorem disabled_global_has_no_manifest_participant (g : Bool) (c : Nat → Component)
    (files : List File) (h : complete g c files) (disabled : g = false)
    (f : File) (hf : f ∈ files) : c f.path ≠ .global := by
  intro bad
  have member := h.2.1 f hf
  rw [bad, disabled] at member
  simp [required_exact] at member

theorem manifest_enumeration_order_is_irrelevant (r : Record) (o : Observation)
    (c : Nat → Component) (other : List File) (h : o.actual.Perm other) :
    valid r {o with actual := other} c ↔ valid r o c := by
  constructor
  · intro ⟨v, clear⟩
    exact ⟨⟨v.reader, v.schema, v.normalized, v.physical, v.entries, v.identity, v.versions, v.unique,
      v.actual.trans h.symm, v.participants, v.language⟩, clear⟩
  · intro ⟨v, clear⟩
    exact ⟨⟨v.reader, v.schema, v.normalized, v.physical, v.entries, v.identity, v.versions, v.unique,
      v.actual.trans h, v.participants, v.language⟩, clear⟩

-- One optional authority, not independent per-component states.
def replace (_authority : Option Record) (next : Record) : Option Record := some next

theorem publication_has_one_authoritative_state (old : Option Record) (next : Record) :
    replace old next = some next := rfl

def witnessComponent (n : Nat) : Component :=
  match n with
  | 0 => .work | 1 => .tooling | 2 => .shared | 3 => .workCli
  | 4 => .skillCli | 5 => .hostWork | _ => .hostTooling

def witnessRecord : Record := ⟨⟨1, .codex⟩, ⟨2, 3⟩, false, [97, 117, 116, 111],
  [⟨0, 10⟩, ⟨1, 11⟩, ⟨2, 12⟩, ⟨3, 13⟩, ⟨4, 14⟩, ⟨5, 15⟩, ⟨6, 16⟩]⟩

def witnessObservation : Observation :=
  ⟨witnessRecord.installation, witnessRecord.versions, witnessRecord.files, none,
    true, true, true, false, fieldNames "root-field", fieldNames "file-field"⟩

theorem valid_state_with_distinct_versions_is_reachable :
    valid witnessRecord witnessObservation witnessComponent := by
  refine ⟨⟨rfl, ⟨.refl _, .refl _⟩, by decide, rfl, rfl, rfl, rfl, ?_, .refl _, ?_, rfl⟩, rfl⟩ <;>
    simp [witnessRecord, complete, required_exact, witnessComponent]

theorem mismatched_global_language_rejects (r : Record) (o : Observation)
    (c : Nat → Component) (enabled : r.globalEnabled = true)
    (mismatch : o.globalLanguage ≠ some r.responseLanguage) : inspect r o c = none := by
  apply state_existence_does_not_establish_validity
  intro h
  exact mismatch (by simpa [enabled] using h.1.language)

def globalWitnessComponent (n : Nat) : Component :=
  if n = 7 then .global else witnessComponent n

def globalWitnessRecord : Record :=
  { witnessRecord with
    globalEnabled := true
    responseLanguage := [74, 97, 112, 97, 110, 101, 115, 101]
    files := witnessRecord.files ++ [⟨7, 17⟩] }

def globalWitnessObservation : Observation :=
  { witnessObservation with
    actual := witnessObservation.actual ++ [⟨7, 17⟩]
    globalLanguage := some globalWitnessRecord.responseLanguage }

theorem enabled_global_with_matching_language_is_reachable :
    valid globalWitnessRecord globalWitnessObservation globalWitnessComponent := by
  refine ⟨⟨rfl, ⟨.refl _, .refl _⟩, by decide, rfl, rfl, rfl, rfl, ?_, .refl _, ?_, rfl⟩, rfl⟩ <;>
    simp [globalWitnessRecord, witnessRecord, complete, required_exact, globalWitnessComponent, witnessComponent]

end AgentWorkKit.Installer.State
