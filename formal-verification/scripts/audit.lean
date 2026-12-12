import Lean
import Lean.Replay
import Lean.Util.CollectAxioms

open Lean

-- Audit compiled declarations by their owning module, including private helpers.
-- Upstream imports are trusted; project declarations are replayed into a fresh
-- environment containing only upstream modules, never the project itself.
def main (args : List String) : IO Unit := do
  initSearchPath (← findSysroot)
  let expected := args.toArray.map String.toName
  unless expected.contains `AgentWorkKit do
    throw <| IO.userError "missing root module"
  let env ← importModules #[{module := `AgentWorkKit}] {} 0
  for name in expected do
    unless env.header.moduleNames.contains name do
      throw <| IO.userError s!"module not imported: {name}"
  let project (name : Name) := name == `AgentWorkKit || Name.isPrefixOf `AgentWorkKit name
  for name in env.header.moduleNames do
    if project name && !expected.contains name then
      throw <| IO.userError s!"compiled module has no source: {name}"
  let mut constants : Std.HashMap Name ConstantInfo := {}
  let mut theoremCount := 0
  let mut generatedCount := 0
  let mut modulesWithTheorems : NameSet := {}
  for (name, info) in env.constants do
    if let some idx := env.getModuleIdxFor? name then
      let owner := env.header.moduleNames[idx.toNat]!
      if project owner then
        if info matches .axiomInfo _ then
          throw <| IO.userError s!"project axiom: {name}"
        -- Lean generates unsafe runtime implementations (e.g. ctorIdx._impl).
        -- Source policy rejects handwritten unsafe/partial declarations. These
        -- compiler helpers cannot be used by safe proofs and are not replayed.
        if info.isUnsafe || info.isPartial then
          generatedCount := generatedCount + 1
        else
          constants := constants.insert name info
        let (axioms, _) ← (collectAxioms name : CoreM (Array Name)).toIO
          {fileName := "audit", fileMap := default} {env := env}
        for dependency in axioms do
          unless #[`propext, `Classical.choice, `Quot.sound].contains dependency do
            throw <| IO.userError s!"unapproved transitive axiom: {name}: {dependency}"
        if info matches .thmInfo _ then
          theoremCount := theoremCount + 1
          modulesWithTheorems := modulesWithTheorems.insert owner
  for name in expected do
    if name != `AgentWorkKit && !modulesWithTheorems.contains name then
      throw <| IO.userError s!"business module has no theorem: {name}"
  let upstream := env.header.moduleNames.filter (!project ·)
  let base ← importModules (upstream.map fun name => {module := name}) {} 0
  if base.header.moduleNames.any project then
    throw <| IO.userError "replay base unexpectedly contains project modules"
  let _ ← base.toKernelEnv.replay constants
  IO.println s!"Integrity passed: {expected.size} modules; {theoremCount} theorems; {constants.size} declarations replayed; {generatedCount} compiler runtime helpers excluded from replay; allowed axioms: propext, Classical.choice, Quot.sound"
