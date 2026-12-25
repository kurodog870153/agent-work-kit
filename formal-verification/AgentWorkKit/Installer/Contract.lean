module

public import Init

@[expose] public section

namespace AgentWorkKit.Installer

-- os-scripts/common/installer/*.tsv. scripts/check.py checks this projection
-- against every source row before the audited build. Native IO remains external.
namespace Identity

inductive Host where
  | codex | claude
  deriving DecidableEq, Repr

inductive Component where
  | work | tooling | shared | workCli | skillCli | hostWork | hostTooling | global
  deriving DecidableEq, Repr

inductive Participant where
  | root | hostWork | hostTooling | global
  deriving DecidableEq, Repr

end Identity

namespace Ownership

inductive GlobalTarget where
  | absent | identical | ownedDifferent | unknownDifferent | unsafeTarget
  deriving DecidableEq, Repr

inductive Action where
  | skip | install | unchanged | replace | confirm | reject
  deriving DecidableEq, Repr

end Ownership

namespace Contract

open Identity Ownership

structure OptionRow where
  kind : String
  name : String
  canonical : String
  arity : Nat
  valueKind : String

structure HostRow where
  host : Host
  rootParent : String
  globalParent : String
  globalFile : String

structure ResourceRow where
  component : Component
  sourceKind : String
  sourcePath : String
  scope : String
  relativePath : String
  manifestKind : String
  participant : Participant

structure StateRow where
  kind : String
  name : String
  value : String

structure TransactionRow where
  kind : String
  name : String
  classification : String
  ordinal : Option Nat

structure PolicyRow where
  enabled : Bool
  interactive : Bool
  target : Option GlobalTarget
  action : Action

structure LanguageRange where
  kind : String
  first : Nat
  last : Nat

-- BEGIN INSTALLER DATA
def options : List OptionRow := [
  ⟨"option", "--help", "--help", 0, "none"⟩,
  ⟨"option", "-h", "--help", 0, "none"⟩,
  ⟨"option", "--host", "--host", 1, "host"⟩,
  ⟨"option", "--base-dir", "--base-dir", 1, "path"⟩,
  ⟨"option", "--instructions-dir", "--instructions-dir", 1, "path"⟩,
  ⟨"option", "--response-language", "--response-language", 1, "language"⟩,
  ⟨"option", "--global-instructions", "--global-instructions", 1, "yes_no"⟩,
  ⟨"option", "--non-interactive", "--non-interactive", 0, "none"⟩,
  ⟨"option", "--dry-run", "--dry-run", 0, "none"⟩,
  ⟨"option", "--verbose", "--verbose", 0, "none"⟩
]

def identities : List HostRow := [
  ⟨.codex, ".agents", ".codex", "AGENTS.md"⟩,
  ⟨.claude, ".claude", ".claude", "CLAUDE.md"⟩
]

def resources : List ResourceRow := [
  ⟨.work, "skill_tree", "skills/work", "install", "skills/work", "tree", .root⟩,
  ⟨.tooling, "skill_tree", "skills/tooling", "install", "skills/tooling", "tree", .root⟩,
  ⟨.shared, "skill_tree", "skills/shared", "install", "skills/shared", "tree", .root⟩,
  ⟨.workCli, "binary", "bin/work", "install", "bin/work", "file", .root⟩,
  ⟨.skillCli, "binary", "bin/skill", "install", "bin/skill", "file", .root⟩,
  ⟨.hostWork, "entry_template", "skills/work/SKILL.md", "host", "host-skills/work/SKILL.md", "file", .hostWork⟩,
  ⟨.hostTooling, "entry_template", "skills/tooling/SKILL.md", "host", "host-skills/tooling/SKILL.md", "file", .hostTooling⟩,
  ⟨.global, "global_template", "instructions/global-instructions.md", "global", "global", "file", .global⟩
]

def state : List StateRow := [
  ⟨"root-field", "host", "host"⟩,
  ⟨"root-field", "version", "version"⟩,
  ⟨"root-field", "rust_workspace_version", "version"⟩,
  ⟨"root-field", "base_dir", "absolute-path"⟩,
  ⟨"root-field", "global_instructions_dir", "nullable-path"⟩,
  ⟨"root-field", "response_language", "language"⟩,
  ⟨"root-field", "status", "status"⟩,
  ⟨"root-field", "files", "manifest"⟩,
  ⟨"file-field", "path", "relative-path"⟩,
  ⟨"file-field", "sha256", "sha256"⟩,
  ⟨"constant", "state-file", "install-state.json"⟩,
  ⟨"constant", "status", "installed"⟩,
  ⟨"constant", "language-default", "auto"⟩,
  ⟨"constant", "language-max-utf8-bytes", "256"⟩,
  ⟨"language-trim", "0020", "0020"⟩,
  ⟨"language-trim", "00A0", "00A0"⟩,
  ⟨"language-trim", "1680", "1680"⟩,
  ⟨"language-trim", "2000", "200A"⟩,
  ⟨"language-trim", "202F", "202F"⟩,
  ⟨"language-trim", "205F", "205F"⟩,
  ⟨"language-trim", "3000", "3000"⟩,
  ⟨"language-reject", "0000", "001F"⟩,
  ⟨"language-reject", "007F", "009F"⟩,
  ⟨"language-reject", "2028", "2029"⟩
]

def transactions : List TransactionRow := [
  ⟨"participant", "root", "directory", some 1⟩,
  ⟨"participant", "host-work", "directory", some 2⟩,
  ⟨"participant", "host-tooling", "directory", some 3⟩,
  ⟨"participant", "global", "external-copy", some 4⟩,
  ⟨"journal", "basename", ".agent-work-kit-txn", none⟩,
  ⟨"journal", "format", "host-directory-v3", none⟩,
  ⟨"journal", "marker", "committed", none⟩,
  ⟨"journal", "plan", "plan", none⟩,
  ⟨"journal", "temporary", "plan.tmp", none⟩,
  ⟨"journal", "created", "created", none⟩,
  ⟨"journal", "staged", "staged", none⟩,
  ⟨"journal", "backup", "backup", none⟩,
  ⟨"journal", "fingerprints", "fingerprints", none⟩,
  ⟨"phase", "prepare", "-", some 1⟩,
  ⟨"phase", "apply", "-", some 2⟩,
  ⟨"phase", "verify", "-", some 3⟩,
  ⟨"phase", "commit", "-", some 4⟩,
  ⟨"phase", "after-commit", "-", some 5⟩,
  ⟨"phase", "publish", "-", some 6⟩,
  ⟨"phase", "cleanup", "-", some 7⟩,
  ⟨"recovery", "uncommitted", "rollback", none⟩,
  ⟨"recovery", "committed", "finish", none⟩
]

def policy : List PolicyRow := [
  ⟨false, false, none, .skip⟩,
  ⟨false, true, none, .skip⟩,
  ⟨true, false, some .absent, .install⟩,
  ⟨true, false, some .identical, .unchanged⟩,
  ⟨true, false, some .ownedDifferent, .replace⟩,
  ⟨true, false, some .unknownDifferent, .skip⟩,
  ⟨true, false, some .unsafeTarget, .reject⟩,
  ⟨true, true, some .absent, .install⟩,
  ⟨true, true, some .identical, .unchanged⟩,
  ⟨true, true, some .ownedDifferent, .replace⟩,
  ⟨true, true, some .unknownDifferent, .confirm⟩,
  ⟨true, true, some .unsafeTarget, .reject⟩
]

def languageRanges : List LanguageRange := [
  ⟨"language-trim", 32, 32⟩,
  ⟨"language-trim", 160, 160⟩,
  ⟨"language-trim", 5760, 5760⟩,
  ⟨"language-trim", 8192, 8202⟩,
  ⟨"language-trim", 8239, 8239⟩,
  ⟨"language-trim", 8287, 8287⟩,
  ⟨"language-trim", 12288, 12288⟩,
  ⟨"language-reject", 0, 31⟩,
  ⟨"language-reject", 127, 159⟩,
  ⟨"language-reject", 8232, 8233⟩
]

def languageLimit : Nat := 256
-- END INSTALLER DATA

theorem distinct_host_roots :
    (identities.map HostRow.rootParent).Nodup := by decide

theorem no_alias_can_take_a_value :
    (options.filter (fun row => row.name != row.canonical)).all (fun row => row.arity == 0) = true := by
  decide

theorem no_resource_shares_a_manifest_path :
    (resources.map ResourceRow.relativePath).Nodup := by decide

theorem verification_precedes_commit_and_publication :
    (transactions.filter (fun row => row.kind == "phase")).map TransactionRow.name =
      ["prepare", "apply", "verify", "commit", "after-commit", "publish", "cleanup"] := by decide

end Contract
end AgentWorkKit.Installer
