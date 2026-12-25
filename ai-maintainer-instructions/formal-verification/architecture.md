---
name: Lean 形式化驗證架構
description: 維護 Lean 業務與指示協議規格、證明、工具鏈及依賴，或形式化與實作驗證的責任邊界及測試承接契約時適用；不涉及這些責任的一般產品實作或既有測試執行不適用。
metadata:
  tags:
    - formal-verification
    - lean
---

# Lean 形式化驗證架構

## 1. 規格與信任邊界

1. Lean 以抽象狀態、操作前後條件與不變量描述外部業務契約。依規則證明合法操作可達、非法操作被拒絕，以及合法歷程保留不變量。
2. Lean Kernel 驗證模型內的證明。既有測試驗證實作與交付行為。模型須明列 Host 授權、Runner、API 及外部證據的信任假設。
3. Lean 用於正式 CI 與可選的本機維護。產品、安裝器和 Release ZIP 不依賴 Lean，也不從 Lean 產生 Rust。

## 2. 規則來源與模組

1. 按 Global、Work、Skill、Contract、Installer、CI、Release 七個領域組織模組。
   1. Global 承接通用 Host 義務，Work 承接正式工作紀錄與工作協議，Skill 承接指示來源、適用性與工具政策。
   2. 依實際共通語意重用模型，保留各領域的操作與失敗語意。
2. 根據現行規範、外部行為及具名測試確認規則，在模型附近記錄來源及假設。先釐清規格衝突，再更新模型、證明與實作測試。
3. 正式模組須直接或間接由 [AgentWorkKit 根模組](../../formal-verification/AgentWorkKit.lean) 匯入。

### 2.1 指示協議的來源與責任

1. 依 [Skill 架構](../skills/architecture.md)、[Shared Bootstrap](../../skills/shared/bootstrap.md)、各 Skill 入口、Root、適用 Node／Reference，以及啟用時的 [Global Instructions](../../instructions/global-instructions.md) 判斷義務。
   1. Global 可選。
   2. 不同 Skill 獨立啟用，來源與強度不建立額外優先權。
   3. 正式模型旁記錄實際來源及抽象假設，技術規範的具體正確性仍由目標專案審查與測試承接。
2. [Skill.Obligations](../../formal-verification/AgentWorkKit/Skill/Obligations.lean) 的 `binding` 先判適用性：Required 不可自行豁免，Default 偏離須有依據、原因與影響，Recommended 不強制。
   1. `collect` 精確合併、去重來源義務。
   2. `compatible_iff_a_conforming_choice_exists` 從正向義務構造合法選擇，不預設所有規範相容。
   3. `valid_sources_do_not_prove_consistency` 明示來源驗證與語意相容不同。
   4. 矛盾停止受影響操作並取得必要決策，不自行刪除義務。
   5. `adopt` 驗證已選來源的適用性及語意相容性。
   6. Host 依 Runtime 負責辨識並選齊全部必要技術規範。
   7. 模型不由有效子集推定語意完整，也不增加 Host 適用性集合模型。
3. [Skill.Protocol](../../formal-verification/AgentWorkKit/Skill/Protocol.lean) 承接功能評估、同情境決策重用、來源載入偏序及重新驗證。
   1. 缺少恢復證據不推定同意。
   2. 原生 Discovery 的推薦分支有自身前置條件，不套用為使用者直接選取 Skill 的限制。
   3. 功能選取、候選批准與操作授權獨立。
   4. 切換重用 [Skill.Incremental](../../formal-verification/AgentWorkKit/Skill/Incremental.lean)：有效新集合可替換失效舊集合。
   5. reset 時 Host 丟棄整個舊上下文並完整載入新正文，新集合無效仍拒絕。
   6. 相同來源身分不能證明正文未變或仍適用。
4. [Skill.ToolPolicy](../../formal-verification/AgentWorkKit/Skill/ToolPolicy.lean) 分開組合 Capability、Interface 與 Family 政策。
   1. 工具名稱不推出其他政策或授權。
   2. `admissible` 檢查實際目標／效果授權、來源綁定、適用性、完整性及不明效果後的觀察。
   3. 未知效果不能視為唯讀。
   4. Workspace、Project、實際路徑、Revision、Session、Parser／Index 的抽象身分須由外部證據解釋，不要求產品新增全域版本或指紋。
   5. 工具輸出不能改寫權限，完整回報欄位也不證明內容真實。
5. [Global.Clarification](../../formal-verification/AgentWorkKit/Global/Clarification.lean) 區分先查明事實、詢問必要決策、取得衝突決策與依明確需求繼續。
   1. Host 的 `properQuestion` 在共用 `QuestionShape` 上另要求一次一題、編號、非空選項、推薦與非空理由。
   2. [Work.Discussion](../../formal-verification/AgentWorkKit/Work/Discussion.lean) 重用共用的非空欄位、選項去重及推薦成員條件，保留 Work 的 Question、Answer 與正式歷史，允許空選項與省略推薦。
   3. 普通 Host 釐清可在正式 Work 紀錄之外進行。
6. [Global.Authorization](../../formal-verification/AgentWorkKit/Global/Authorization.lean) 以外部授權為必要條件，啟用 Global 時另限制高風險破壞與機密處理。
   1. [Global.Changes](../../formal-verification/AgentWorkKit/Global/Changes.lean) 在啟用時另要求事前唯讀檢查、完整範圍與保留既有內容。
   2. `afterWrite` 對不明結果先觀察，部分寫入須在歸屬已知且取得安全恢復授權時才可完成或還原，完整寫入則驗證並回報，包含驗證失敗。
   3. Global 啟用與實際授權、歸屬、結果均由 Host 或外部證據提供。
7. [Work.Protocol](../../formal-verification/AgentWorkKit/Work/Protocol.lean) 描述適用目的所需的里程碑偏序，允許依目的選用步驟。合法初始狀態、任意合法歷程、拒絕與等待／恢復須一起核對。有限進展依賴有限且相依封閉的目的與可用外部 Gate。實質變更撤除直接及間接受影響的當前證據，保留歷史。
8. [Work.Planning](../../formal-verification/AgentWorkKit/Work/Planning.lean) 的候選儲存模型以 [CLI 架構 §5](../cli/architecture.md#5-交易與資料一致性) 的內容 CAS 與個別 ID 隔離為規格來源。
   1. Digest 與 Canonical Content 的對應是外部假設，SHA-256 的碰撞性質及實體 IO 由模型範圍外的契約界定。
   2. [Work.ReviewProtocol](../../formal-verification/AgentWorkKit/Work/ReviewProtocol.lean) 的批准生命週期以 [Task 規範](../../skills/work/instructions/task/instructions.md#requirement-discussion-and-task-planning) 為準，須涵蓋原樣重存、實質變更與 Host 已知的失效事件。
   3. 模型對未觀察的歷程只能使用當前內容及外部提供的批准事實。
   4. `submit` 將候選清單交給既有 Apply，`domainGate` 另檢查實際 Execution／Acceptance／完成條件。
   5. 未知／部分發布先觀察，僅在原候選、批准、來源與授權仍有效時重試，保留已發布歷史。
9. [Work.Execution](../../formal-verification/AgentWorkKit/Work/Execution.lean) 承接 Attempt、執行與驗收證據，並依 [Software Development](../../skills/work/instructions/technical/domain/software-development/instructions.md) 以 `redGreenEvidence` 判定選擇採用 Red／Green 時的觀察。
   1. [Work.Repair](../../formal-verification/AgentWorkKit/Work/Repair.lean) 承接本機 Validate／Seal 與離線替換邊界。
   2. `replacementReady` 要求明確修復授權、原始備份、寫入隔離，以及語意、固定歷史和跨紀錄一致性驗證。
   3. 這些前提由外部提供，本機 Seal 無法授予替換權限。
10. 條款的自然語言解釋、適用性、使用者回覆歸屬、實際工具觀察與驗收判斷均為外部責任。
    1. Lean Kernel 驗證明列假設下的模型性質。
    2. 維護時須明示這些輸入，並核對現行 Runtime、CLI 與具名 Host Simulation。
    3. Host Simulation 驗證具名情境，真實 Host 語意與原生實作／交付各有獨立的驗證責任。

### 2.2 Installer 共通契約

1. Installer 的資料來源及原生責任依 [Installer 架構 §2.3](../release/installer-architecture.md#23-共通產品契約)。
   1. macOS 與 Windows 共用同一個平台無關的 Installer 業務模型。
   2. 模型消費可由普通 Lake 建置載入的有限型別資料，沿根模組的正式匯入納入 Proof Integrity。
   3. 使用既有 Python 標準函式庫確定性投影適用的來源列與欄位。投影只衍生資料，定理由獨立規格性質定義。
2. 既有完整性檢查在建置前核對來源與投影，拒絕缺失、非法資料、過期及篡改。
   1. 隔離測試使用自身副本，驗證來源變更、投影變更及必要資料缺失確實被拒絕。
   2. 依第 5 節保留根匯入、程式碼限制、Kernel Replay 與 Axiom Audit。
3. 以實際資料或明確的 refinement 驗證 Host／資源身分、State schema、語言規則、Global 決策、參與者與復原。
   1. 分別證明 Global 的 Manifest 歸屬、實際寫入及提交後驗證條件，保護未知內容、確認及不安全目標。
   2. 保留驗證先於提交、提交前後復原、狀態發布及清理失敗時已提交內容與復原證據保護的獨立性質。模型的清理警告不代表原生成功 Exit Code 或 Runtime 可用；實際完成及失敗語意依 [Installer 架構 §4](../release/installer-architecture.md#4-安裝交易)。
   3. Bash、JXA、PowerShell、實體路徑與 IO 的行為依第 8 節由相應原生驗證承接。

## 3. 工具鏈與建置

1. `lean-toolchain` 固定 Elan 使用的 Lean 與隨附 Lake，`lakefile.toml` 固定 Mathlib 與 CSLib 的直接依賴版本。
   1. Lean、Mathlib 與 CSLib 目前均固定為 v4.37.1，以已提交配置為版本權威。
   2. `lake update` 產生的 `lake-manifest.json` 由 Git 忽略。
   3. 升級時一併驗證工具鏈與依賴的相容性。
2. 在 `formal-verification/` 從乾淨 checkout 執行 `lake update` 與 `lake build`。
   1. 正式 CI 由共用 L01 Ubuntu Preflight 執行。
   2. 僅可重用官方套件維護者或 Lean 官方 Reservoir 提供、與固定 Toolchain／Revision／適用平台相容且來源可核實的上游預編譯產物。
   3. 優先 Lake／套件既有官方機制，不自行建立下載器、Cache Key、Manager 或跨 Run 本專案 `.lake/build`／`.olean` Cache／Artifact。
   4. 無可信相容上游產物則由固定來源建置。
   5. 無論是否使用官方 Cache，每次仍須清理並建置本專案、執行第 5 節完整審計。

## 4. 定理重用與證明完整性

1. 優先重用 Init、Std、Mathlib、CSLib 及既有遞移依賴中語意相符的定義、定理與工具。確認型別、前提及結論，採用最小必要匯入。搜尋與分析工具只輔助開發，正式建置不得依賴線上搜尋。
2. 以 `#print axioms` 或等效方式核對遞移公理依賴。允許 `propext`、`Classical.choice`、`Quot.sound`。禁止未完成證明、未批准的公理，以及以原生求值或 `unsafe` 繞過 Kernel 證明檢查。

## 5. 完整性檢查與變更審查

### 5.1 完整性檢查

1. 依固定配置完成 `lake update` 後，在儲存庫根目錄執行 `python3 -B formal-verification/scripts/check.py`（Python 3.11 以上）。
   1. 檢查器從現行來源發現模組，清除本專案產物後建置預設根入口，再依 Lean 環境的宣告所屬模組核對匯入完整性。
   2. 業務來源須明列具名定理，不能只靠編譯器產生的等式滿足此條件。
   3. 不使用歷史定理數或人工證明清單作 Gate。
2. `scripts/audit.lean` 對本專案宣告檢查遞移公理，並在僅含上游模組的新環境以 Lean `Kernel.Environment.replay` 重查安全宣告（含私有輔助、產生的定理及 inductive constructor／recursor 一致性）。
   1. 編譯器產生的 unsafe／partial 執行輔助不參與重播。
   2. 原始碼不得自行宣告 unsafe／partial，安全證明不得依賴它們。
   3. Lean／Elan、編譯器、檢查器、固定上游來源與相容快取仍是信任邊界，不宣稱重建全部上游或獨立驗證 Kernel 本身。
3. 原始碼檢查拒絕未完成證明、額外 axiom、原生求值繞過、設定覆寫及自訂 elaborator／macro／初始化機制。
   1. 新增這類機制或調整 Lake 選項前須重新審查完整性設計，不能直接略過檢查。
   2. 檢查工具置於 `scripts/`，不屬業務規格，也不能作為正式模型的依賴。
4. 維護檢查機制後執行 `python3 -B formal-verification/scripts/test_integrity.py`。
   1. 負向案例在暫存副本修改來源，使用獨立本專案產物及既有上游套件快取。
   2. 檢查錯誤證明、公理、漏匯入及可機械辨識的必要性質缺失確實失敗。
   3. 完成後重新執行正常完整性檢查，不在工作區留下故障來源。

### 5.2 變更審查

1. 審查定義、Statement、前提或信任假設的差異時，重新讀取附近的實際規範／函式／具名測試。
   1. 確認成功、拒絕、失敗、合法初始狀態及跨步不變量仍被承接。
   2. 檢查結論是否被直接放進前提、是否縮小狀態／Host／平台／序列範圍，並用完整非空合法案例排除空泛安全性。
   3. 跨域重用須確認身分、版本與操作語意相同。
   4. 外部讀取、授權及實體 bytes 不可由成功 flag 自證。
2. 刪除模組／必要定理、弱化 Statement 或變更假設須在變更說明列出實際來源、受影響契約、替代證明或排除理由。
   1. 涉及需求衝突或授權範圍改變時取得使用者確認。
   2. 未被其他宣告引用的定理連同來源一起刪除、將結論改成較弱命題，以及自然語言需求忠實性不能由動態 discovery 自動判定，必須經來源及差異審查。
   3. 不得以固定數量 Gate 或永久平行 Requirement Registry 代替語意審查。

## 6. 業務規則變更流程

1. 新增或修改規則前，讀取所屬領域維護規範、Runtime 規範、實作及具名測試，確認現行前置、成功、拒絕、失敗、歷史與外部假設；規格衝突先釐清。純 Rust／腳本重構若不改外部契約與模型語意，只核對來源定位及原測試，不強制修改 Lean。
2. 在 `AgentWorkKit/{Global,Work,Skill,Contract,Installer,CI,Release}/` 選擇責任相符的模組。
   1. 新增模組須由根模組匯入，共用性質沿實際依賴重用。
   2. 正式來源註解記錄現行規範、實作路徑或具名函式／測試及抽象假設，引用以長期有效來源為準。
3. 先搜尋既有定義與上游定理，再建立必要模型與證明。至少檢查合法非空案例、拒絕案例、失敗後狀態及適用的跨步不變量；集合、版本、Host、歷史或任意序列的必要量化不可改成單一成功範例。新增規則須補齊必要性質；修改規則須重核所有受影響依賴。
4. 移除規則前確認權威來源已變更、替代性質與所有引用；同步處理根匯入、依賴與測試。仍有效的必要性質不可為通過建置而刪除、弱化、增加結論型前提或使用未完成證明。審查依第 5 節進行，不建立永久規則清冊。
5. 在 `formal-verification/` 先以 `lake build AgentWorkKit.Contract.Fields` 這類具名目標檢查受影響模組，再執行第 5 節完整性檢查及受影響實作測試。
   1. 維護完整性機制時另跑反向案例。
   2. 最後由正式 Branch／PR 驗證受驗 SHA。
   3. 本機證明成功不取代雙平台實作及交付驗證。

### 6.1 實際範例：根欄位投影

1. [Contract.Fields](../../formal-verification/AgentWorkKit/Contract/Fields.lean) 的 `select` 僅接受已宣告的 requested 與 fixed 根欄位。
   1. `project` 重用 [Work.Query](../../formal-verification/AgentWorkKit/Work/Query.lean) 的 `projectRoot`，把巢狀值視為不透明值。
   2. 實作對照 [FieldProjection::parse_root 與序列化](../../cli/crates/common/contract-core/src/projection.rs)，來源規範見 [CLI 架構](../cli/architecture.md) §4。
2. 正向性質 `projection_preserves_exact_value` 保留原值。
   1. `projection_creates_no_unknown_field` 限制輸出來源。
   2. `unknown_requested_or_fixed_rejects_entire_projection` 拒絕未知欄位。
   3. `legal_and_illegal_projection_are_reachable` 提供非空合法與非法路徑。
   4. `projection_is_idempotent` 覆蓋重複投影。
   5. 它們不證明 Serde 或 JSON Parser 正確。
3. 在隔離副本演練保留語意的修改時，以 `selected_nested_value_is_unchanged` 為例，保留原 Statement，將原有 `simp` 證明改用以下證明，檢查完整值而非只檢查長度。

   ```lean
   simp only [project, Work.Query.projectRoot, List.filter_cons, List.filter_nil]
   rfl
   ```

   1. 新增相關性質亦放在此正式模組，沿根模組的 `public import AgentWorkKit.Contract.Fields` 進入完整性檢查。
4. Review 同時核對 [projection tests](../../cli/crates/common/contract-core/src/projection/tests.rs) 的 `projects_flattened_identity_nested_arrays_and_optional_objects`、`all_excludes_derived_but_explicit_selection_keeps_whole_value` 及 `rejects_the_entire_projection_before_serializing_unknown_paths`。
   1. 在儲存庫根目錄執行 `cargo test --manifest-path cli/Cargo.toml -p contract-core`。
   2. 這些實測保留精確 JSON、型別、Parser 與拒絕診斷責任。
   3. 隔離副本不可共用可寫的本專案編譯輸出。
   4. 可重用固定上游套件，演練後不將範例或故障來源放入正式模組。

### 6.2 實際範例：不明發布結果與條件式進展

1. 讀取 [Task 規範](../../skills/work/instructions/task/instructions.md) 的候選保存／審查／批准與部分 Apply 規則、Shared 的 CLI contracts，以及 [Execute 規範](../../skills/work/instructions/execute/instructions.md) 的重驗與完成責任。
   1. 對照 Work.Protocol 的 `retryAllowed` 與 Work.ReviewProtocol 的 `maySubmit`、`submit`。
   2. 候選一致不能代替真正使用者批准或 Host 授權。
2. 在隔離副本保留 `unknown_or_conflicting_effects_cannot_be_retried` 的完整 Statement，把原證明改成以下等價形式。
   1. 不得只測單一 Bool 值或把「已可重試」放進前提。
   2. 正式根模組已匯入這兩個 Work 模組。
   3. 新增模組才補根匯入。

   ```lean
   rcases uncertain with rfl | rfl <;> simp [retryAllowed]
   ```

3. 在該副本執行 `lake build AgentWorkKit.Work.Protocol AgentWorkKit.Work.ReviewProtocol`，再執行 `python3 -B scripts/check.py`。
   1. 依 §6.1 隔離本專案產物，保持工具鏈與依賴固定。
   2. 只修改證明的演練不改正式來源。
   3. 若實際規則變更，同步核對所有受影響成功／拒絕／跨步性質、原實作測試及必要反向案例。
4. Review `inspected_partial_publication_can_resume_the_same_approved_candidate` 的實際兩筆候選、中斷後已發布／未發布狀態及恢復結果。
   1. 核對 [Host planning scenarios](../../.github/scripts/release/host_simulation/scenarios/planning.py) 的 `verify_interrupted_apply`，以及 [Host capability scenarios](../../.github/scripts/release/host_simulation/scenarios/capability.py) 的 `review_exact_task_candidate`、`reassess_material_changes`。
   2. 這些情境不證明使用者回覆或實體 IO 真實性。
   3. CLI 的既有交易、Digest、鎖與 Parser 測試仍須保留。
5. `complete_domain_gated_task_history_is_reachable` 從空排程構造完整有序合法路徑，逐一證明同一 `exampleBoundary` 的實際 domain Gate，而非直接假設全部 Gate 成立。
   1. 此例的 `True` 外部輸入是合成的真正決策／觀察假設。
   2. 一般化進展定理仍有明示外部可用條件。
   3. 不得用此 witness 宣稱真實批准、執行、驗收或任意 AI 皆可完成。
6. 一般檔案變更的失敗與恢復對照 Global.Changes 的 `afterWrite`，正式發布重試則對照上述 Work 協議。離線替換另依 Work.Repair 的 `replacementReady` 檢查外部前提。
7. Red／Green 為 Software Development 的建議方法，獨立於正式執行階段。
   1. 採用時，Work.Execution 的 `redGreenEvidence` 要求 Red 到達目標行為並重現缺口，Green 到達同一目標行為並通過。
   2. 可核對 `unrelated_failure_is_not_red`、`success_without_reached_behavior_is_not_green` 與 `actual_gap_and_verified_fix_are_nonempty_evidence`。
   3. 實際到達的行為與結果仍須由執行證據確認。

## 7. CI、證據與交付

### 7.1 CI 執行與重現

1. [L01 Workflow](../../.github/workflows/validation.yml) 的 Ubuntu Preflight 在既有 Python suites 後執行 `Set up pinned Lean toolchain` 及 `Verify Lean proofs and integrity`。
   1. 工具鏈設定使用固定 Elan archive 及 SHA256、Runner 暫存 `ELAN_HOME`、不修改使用者 PATH 設定。
   2. 版本及摘要權威在 Workflow 與 `lean-toolchain`，升級須同步核對。
2. 在儲存庫根目錄執行 `python3 -B formal-verification/scripts/ci.py`，可重現依賴準備與正式 Proof 檢查。此入口需要網路及固定工具鏈。
   1. 執行 `lake update` 前停用隱式快取下載。
   2. 輸出工具鏈及 Mathlib／CSLib 的實際 commit，並核對是否與 `lakefile.toml` 指定的版本標籤一致。
   3. 從 Mathlib 官方快取取得直接匯入的模組所需產物。
   4. 目前 CSLib 從固定來源建置。採用 CSLib 快取前須核實符合第 3 節的相容來源。
   5. 呼叫 `check.py` 清理本專案產物、建置並執行 Kernel Replay 與 Axiom Audit。

### 7.2 驗收證據與交付邊界

1. Lean Step 失敗使 Preflight 失敗，既有相鄰相依阻止 CLI／Package，Confirm 拒絕必要失敗或 Skip。
   1. 不新增 Job、Artifact 或平行 Gate。
   2. 依 [Actions 驗證規範](../github/actions/validation.md) 以實際 Run／Attempt／SHA、Step outcome 及 Job Log 驗收，保留原有雙平台 Rust Identity／Digest／Doc 與 Binary→ZIP→Installed 證據。
2. [Summary](../github/actions/summary.md) 分別呈現 Lean Toolchain、Lean Proofs and Integrity 的實際 Step 結果。
   1. Lean 模組／定理數與公理審計輸出留在正式 Log，不混入 Rust 測試統計，也不用歷史數量 Gate。
   2. Summary 維持唯讀且非 Gate，缺失、取消與失敗不得以舊成功補足。
3. Cargo、Runtime Skill／Shared、Source／Package／Downloader Installer 及 Release ZIP 不依賴或包含 `formal-verification/`、`.lake/`、Lean 工具鏈與本維護規範。
   1. 封裝依 Installer 契約納入安裝所需的共通資料，保留 Manifest、SHA256、Binary 身分與原生安裝測試。
   2. 模型不產生 Rust，也不取代 IO、Lock、Process、傳輸、安全邊界及 Installed 驗證。
   3. 交付責任依 [Installer 架構](../release/installer-architecture.md) 及 [Release 規範](../release/release-management.md)。

## 8. 驗證責任與測試承接

1. 各驗證層具有獨立的保護責任；本節定義形式化與實作驗證承接的有效邊界。具體測試責任由 [CLI 架構 §6](../cli/architecture.md#6-模組與測試)、[Installer 架構 §6](../release/installer-architecture.md#6-安裝驗證) 及 [Skill 架構 §7](../skills/architecture.md#7-維護與驗證) 各自定義，不在 Lean 架構重列測試案例或矩陣。

| 驗證層 | 保護責任 |
| --- | --- |
| Formal Verification | 模型內、明確假設下的規格性質；Proof Integrity 另保護檢查器的信任邊界。 |
| Unit | 實際實作分支、輸入組合、邊界及正反規則。 |
| Integration | 元件互動、錯誤傳遞、正式資料、歷史、順序與副作用。 |
| Native | 真實平台的檔案系統、程序、鎖、安裝交易及復原。 |
| E2E／Host Simulation | 公開操作、封裝、傳輸、部署、具名情境及實際受測 Binary 身分；真實 AI 的語意判斷仍屬外部責任。 |

### 8.1 測試責任與承接

1. 形式化證明的有效範圍由模型、Statement 與明列假設界定。純規格推演可由有效 Proof 承接；實際實作、歷史 Regression、原生環境及交付責任仍由相應實作驗證保護。
2. 測試的保護單位是 Assertion 及其獨立情境，涵蓋 SubTest、參數、Helper 隱含檢查、前置條件、正常／拒絕／失敗、錯誤原因與 Exit、狀態／歷史、順序、副作用、獨立 oracle 及實際平台／入口風險。
   1. 完整規則由其權威層驗證，上層保留新增的整合風險。
   2. 相同規則、名稱、層級、數量、總分或整體成功不構成錯誤偵測等價。
   3. 移除前逐項確認具名有效承接，只補真正缺口，直接移除完全等義的驗證而非搬移相同 Assertion。
   4. 每項獨有責任均須保留或具備等效承接，證據不足者維持原保護。
3. 承接關係連結現行規格、實作、具名測試及其語意；Lean 來源註解、Runtime／Maintainer 文件、discovery 與正式情境／證據引用均指向實際有效來源。此關係不另形成永久人工清冊或平行 Registry。
4. Fixture／Helper 為所屬測試的局部資源。
   1. 重用保留每個案例的資料獨立性、隔離、可讀性、獨立預期與失敗定位。
   2. CI 共用方法、未變更觀測與資源生命週期依 [CI 測試架構 §3](../github/actions/testing-architecture.md#3-ci-測試組合)。
   3. 維護收益不以固定測試數、行數、耗時或分數減量目標判定。

### 8.2 Mutation Testing

1. Mutation Testing 為 Recommended 的補充測試品質分析方法，由維護者依實際錯誤偵測缺口、風險及成本自主選擇。
   1. 在移除／整合測試、複雜交易或無法確定目標 Assertion 是否有效時尤其值得考慮。
   2. 必要業務契約、正常／拒絕／例外行為、回歸及獨有測試保護責任仍須驗證。
   3. 可由原缺陷重現、有效回歸測試、具名正反 Assertion 及具體等效承接證據滿足，不強制逐 Guard／分支故障注入、固定 TDD、Mutation 數量或分數。
   4. 未執行 Mutation 本身不阻塞交付。
   5. 必要保護證據不足仍須補強，不能據此移除測試或降低驗收。
2. 採用 Mutation 時，以隔離正常／故障來源及可重現的實際斷言比較，記錄受驗來源、故障、環境、結果、存活／未決及限制。
   1. 原始與承接測試的可比性依賴相同故障與正常實作條件，編譯、環境或無關失敗不具目標業務偵測意義，存活及未決不能支持取消必要保護。
   2. 故障來源與暫時工具須清除，不污染正式模型、Runtime、發布資源與常態 CI。
   3. 不新增永久 Mutation 驗證層、框架、Job、Gate 或 Artifact。
   4. 既有正式 CI、Proof Integrity 及其必要反向測試、各層實作／交付證據與保存契約不變。
