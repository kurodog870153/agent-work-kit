# Issue #173 — AI behavior eval datasets and cross-release benchmarking

## 1. 工作基準與狀態

| 項目 | 值 |
| --- | --- |
| Issue | [#173](https://github.com/kurodog870153/agent-work-kit/issues/173) |
| Issue 確認版本 | updated_at 2026-12-18T06:17:33Z；15 項決策、42 項 Acceptance，全部未完成 |
| Branch | feat/issue-173-ai-behavior-evals |
| 初始 main SHA | 28a584a2c0304ba2592445a7d0f92a6e0e99e84e |
| Release / Rust Workspace | 12.0.0 / 10.0.0 |
| 本次授權 | 建立 Branch、規劃並提交本暫時 task.md；尚未授權實作、升版、PR 或發布 |
| 目前階段 | Task Planning；T01 起均未執行 |
| 正式 AI 量測 | 無；不要求付費呼叫、API Key 或初始實測分數 |

Issue 本文為需求與 Acceptance 權威；本文件為暫時任務、盤點與證據紀錄。開始各 Task 前重新核對受驗 Branch SHA、Issue 需求及適用 Maintainer Instructions；發現實質衝突先確認，不改寫需求以配合實作。Task 完成須以其全部具名 Checkbox 的實際證據為準；未驗證、失敗、證據不足維持未完成。Issue 勾選只依實際符合的獨立 Acceptance 更新，不因本規劃提前勾選。建立 PR 前依規範移除本目錄，正式長期契約留在各自權威文件；正式 PR 證據使用既有 GitHub Actions，不轉存日誌至 report.md。

## 2. 已確認需求與限制

下表為工作導引，細節以 Issue §2 為準，不建立第二份永久規格。

| 決策 | 執行重點 |
| --- | --- |
| D01 | Dataset-only，唯一結果保存例外為正式 Markdown 摘要；本地按需評估，不新增執行框架、CI 或產品依賴 |
| D02 | Pretty JSON UTF-8、單一標準 JSON Schema；代表性單輪／多輪／多重判定實際第三方格式映射 |
| D03 / C01 | 四根欄位 id/input/expected_output/metadata；共用 required/forbidden、可選 compliance、來源及單一 benchmark.dimension；全域唯一 ID |
| D04 / C04 | 真實多輪，逐輪及整體判定；未成立前置不得提供後續批准或補造結果 |
| D05 / C03 | 分類式文字前置、隔離環境、等價業務狀態、受測版本自身資源；Baseline 允許合理替代 |
| D06 | 獨立 AI 行為責任，正常／拒絕／例外及必要多輪，優先重用、不固定案例數量 |
| D07 / C02 | PASS/FAIL/INCONCLUSIVE/NOT_RUN 與不適用；明確違規優先；Benchmark 與 Compliance 獨立；實證優先 |
| D07-01 | 受測及 Judge 用量分離，失敗與重試計入；效率不計入 AWBS |
| D07-02 | B00 原生 Baseline、B03 完整安裝；B01/B02 選用；同組公平比較及歷史有效契約 |
| D07-02-01 | AWBS v1.0 Q01～Q08 固定 15/15/15/15/15/15/5/5；先案例等權平均再維度加權 |
| D07-02-02 / C05 | 共用問題集、同一 Trial 多重判定；Release Metadata 篩選；Full 與 Targeted 分離；不跨版本複製結果 |
| D08 | evals/global、skill、work；單一 Schema、README、report.md；新增 Evals Maintainer Architecture 及導覽 |
| D09 | Runtime 為權威；Lean／Host Simulation 語意與情境重用；不直接依賴既有測試內部程式 |
| D10 | 影響 AI 行為的變更同次維護必要 Dataset；ID、退役、AWBS 版本及 Dataset SHA 契約 |
| D11 | report.md 多 Provider/Model/Host Cohort、Baseline 與 Release 摘要；增量／重測／新增組別；原始證據本地保存 |

不新增 Runner、Evaluator、Adapter、API Client、Token Counter、Report Generator、Result Cache、Result Schema、資料庫、秘密設定、專屬 CI、Gate、Status Check、永久映射清冊或 Runtime/CLI/Installer/Release ZIP 依賴。不因本 Issue 改變既有產品行為或必要驗證責任；不固定案例、檔案、Trial 數、AWBS 門檻或效率改善比例。若真實 AI 未執行，報告明示尚無實測，不把結構檢查、合成演算或腳本結果稱為實測。版本及交付操作另依授權及最新 Release 規範。

## 3. 初步唯讀盤點與缺口

初始 main 的完整 recursive Git tree 未截斷：470 個 tracked blob；instructions/ 與 skills/ 共 38 個檔案；formal-verification/ 下 51 個 Lean 檔（含根模組及其他 Lean 檔）；Host Simulation Python 套件 17 個檔案；Release Metadata 38 份。這是初始實體來源範圍而非業務規則數、案例數或覆蓋率分母。T01 須逐責任深入核對，不將本節當成完整語意盤點。

| 來源與入口 | 初步現況／需深入核對事項 |
| --- | --- |
| AGENTS.md、ai-maintainer-instructions/README.md、TEMPLATE.md | 既有領域探索與 Frontmatter 規範；尚無 evals 領域 |
| ai-maintainer-instructions/github/issues/github-issue-planning.md | Task 可獨立驗收、暫時文件與 PR 前清理 |
| instructions/global-instructions.md | 通用規範、語言偏好、釐清、授權、變更、執行、驗證、安全、回報 |
| skills/shared/bootstrap.md | 安裝與來源身分、語言偏好、Capability、載入／重用、CLI 與信任邊界 |
| skills/work/SKILL.md、skills/work/instructions/instructions.md、task/、execute/ | Work 適用性、Discussion、TASK Preview、執行及驗收、修訂、更正、離線修復；Task 技術 Node/Reference 包含 application/domain/framework/programming-language 等實際分支 |
| skills/tooling/SKILL.md、skills/tooling/instructions/ | 獨立 Tooling、Root、capabilities/interfaces/families、AST/LSP/MCP/Serena/Tree-sitter 等適用政策 |
| ai-maintainer-instructions/skills/architecture.md §7、formal-verification/architecture.md §8 | 驗證層獨立、具名 Assertion 及承接、不宣稱腳本或 Proof 為真實 AI |
| formal-verification/AgentWorkKit/{Global,Skill,Work,Contract,Installer,CI,Release}/、根模組 | Global 已獨立；優先萃取 Global/Skill/Work，Contract 等僅在涉及 AI 判斷時納入 |
| cli/crates/{common,work,skill}/ 及 CLI architecture | 現行 typed CLI discovery、公開契約、正式 Store、失敗診斷；Unit/Integration 只萃取 Host 獨有責任 |
| .github/scripts/release/host_simulation/ | scenarios/capability.py、discovery.py、discussion.py、planning.py、task.py、correction.py、repair.py、temporary_storage.py、installed.py，以及 CLI/records/evidence 等 helper；重用情境語意而非直接依賴 |
| .github/scripts/tests/{ci,release}/、os-scripts/、Installer architecture | 確定性 CI／Native／部署責任保留；只有真實 AI 自主判斷的缺口納入 |
| .github/release-metadata/、release-management.md、正式 Release Tag | 現有摘要為版本篩選來源，不新增版本清冊；v9.0.1 純 Lean、v6.0.2 License、v7.0.0 混合、v12.0.0 Preview Lifecycle 為初步篩選例，需查證實際差異與效率影響 |
| .github/scripts/release/release_package.py、release_package_integrity.py、相關測試 | package 選取 skills/work、skills/tooling、skills/shared、Global、LICENSE、docs/release/README.md 與指定 installer 模組等正式資源；須確認新增 evals 與維護文件不進入 ZIP 或安裝／Source 路徑 |
| .github/workflows/branch-validation.yml、validation.yml、cli-validation.yml、build-and-validate-packages.yml、release-candidate-validation.yml、pr-release-validation.yml、pr-release-credentials-validation.yml、publish-release.yml | 既有手動 Branch Validation → L01；PR/Release 依既有 L02/L03 與憑證；無 Evals CI，不新增 |
| README.md、evals/、ai-maintainer-instructions/evals/ | main 尚無 Evals 正式資源；根 README 與 Maintainer README 需新增入口 |

已讀取原始 Issue、留言（0）、AGENTS、Maintainer README、TEMPLATE、Issue 規劃、Actions 驗證與測試架構、Release Management，以及初步 Runtime/Package 入口；前階段已核對多個 Lean/Host Simulation 具名情境與歷史 Metadata。T01 仍需逐項閱讀完整適用來源，尤其技術分支及全部必要行為責任，不因曾有初步盤點而跳過。

## 4. 預期修改與保留

| 類型 | 路徑與責任 |
| --- | --- |
| 新增 | evals/schema.json；evals/global/*.json、evals/skill/*.json、evals/work/*.json；evals/README.md；evals/report.md；ai-maintainer-instructions/evals/architecture.md |
| 更新 | README.md、ai-maintainer-instructions/README.md；僅必要入口與導覽 |
| 暫時 | docs/issue-173/task.md；本文件的盤點與驗收證據，PR 前移除 |
| 保留 | Runtime、CLI Rust Workspace、Lean、Host Simulation、Installer、Python/Native Tests、正式 CI、既有 Metadata 格式及發布驗證責任 |
| 交付時另依授權 | VERSION、對應 Release Metadata、單一交付 Commit 與 PR；未授權前維持 12.0.0 / 10.0.0 |

若實際發現現行封裝會誤納新目錄或需修改上述保留項目，不自行擴大需求；先記錄實證、影響與必要決策。第三方映射可在本地既有工具或隔離暫存環境完成，不提交轉換程式、第二份 Dataset 或虛構量測結果。

## 5. Task 順序與 Acceptance 承接

| Task | 成果 | 前置 | Issue Acceptance 主要承接 |
| --- | --- | --- | --- |
| T01 | 全來源、獨有行為責任與案例設計盤點 | 無 | A01-01～04 |
| T02 | 共用 Schema、代表案例、第三方映射及使用說明 | T01 | A02-01～05 |
| T03 | 完整 Global/Skill/Work Dataset | T01、T02 | A03-01～06 |
| T04 | 長期評估、AWBS、比較及維護規範、文件導覽 | T02、T03 | A04-01～06、A05-01～05、A06-01～05 |
| T05 | 正式報告與增量更新契約 | T04 | A07-01～07 |
| T06 | 全體 Dataset／文件／封裝邊界與 Branch 驗收 | T01～T05 | A08-01～03；A08-04 的交付前部分 |
| T07 | 獨立授權之交付準備及 PR 建立 | T06、交付授權 | A08-04 的任務文件生命週期及 PR 前部分 |
| PR 階段（Issue 層） | 正式 PR Release Validation、Credentials Validation 與合併前驗收 | T07 | A08-04 最終核對 |

T02 的 A02-01 先驗證 Schema 及已建立的代表性案例；T03/T06 再核對完整 Dataset，不提前宣稱完整覆蓋。T04 定義報告契約，T05 建立實際 report.md 並驗證契約承接。T06 需取得本 Task 實際 Branch Validation 證據，不依賴 T07/PR。A08-04 跨交付與正式 PR 驗證，Issue 層在其所有適用條件實際成立後才能勾選；不將 PR 才能取得的證據列為任何前置 Task 的完成條件。T07 只在另取得交付授權後執行，不由本次 Task Planning 授權。T07 最後的清理/PR 建立依遠端結果驗收，暫時文件已移除時不重新建立；保留 Issue 層尚未完成的 Acceptance，PR 只摘要實際變更與關聯 Issue。

## 6. Task 詳細規劃

### T01 — 完整來源與獨立 AI 行為責任盤點

目標：形成具證據、去重且可追溯的行為範圍與案例候選清單，識別應由既有確定性層承接的責任。不修改正式來源，不執行付費模型。

- [ ] T01-01 以實際 Branch/base SHA 建立相關 tracked source 清冊，完整閱讀所有適用 Global/Shared/Work/Tooling Runtime（含 Task 技術 Node/Reference 與 Tooling 各分支）、README 與適用 Maintainer 文件。驗證：以 recursive tree 及實際內容逐來源核對直接/間接引用、指令強度、適用性及現行契約；未讀或無法取得來源具體標示，不視為已覆蓋。
- [ ] T01-02 核對適用 Lean 模型與具名定理、全部相關 Host Simulation 情境及實際 Assertion、CLI 公開契約、Rust/Python/Native/Installed 測試的 Host 邊界。驗證：暫時盤點列出來源、語意、前置、外部假設、現有保護及真實 AI 獨有缺口；確定性責任明確排除理由，避免逐定理轉換。
- [ ] T01-03 將適用規則按獨立 AI 行為責任正規化，涵蓋功能選取、合法一般工作、需求及衝突、授權、安全、載入、正式 Work 全生命週期、工具政策、語言及技術指示適用性；分類正常/拒絕/合法例外/失敗/多輪。驗證：逐責任與來源及反例雙向核對，無已識別必要責任遺漏或未解衝突。
- [ ] T01-04 建立候選案例清單，標註主要領域、通用/產品專屬責任、單一 Q 維度（如適用）、前置、觀察及重用/整併理由；以等價業務狀態核對 Baseline 公平性、歷史契約與獨立錯誤偵測。驗證：所有必要行為均有候選承接或明確適當排除，八維度有候選，無無意義等義案例，沒有固定數量或完整產品專屬流程強制。
- [ ] T01-05 盤點正式檔案修改/保留邊界、現有封裝與 CI 直接/間接引用、第三方映射所需能力與本地可用工具（可參考官方文件）；檢查阻礙及適用規範衝突。驗證：確認不新增執行/CI/產品依賴的實作路徑，若有必要決策先取得確認，形成後續 Task 可直接使用的暫時結果。
- [ ] T01-06 完成 A01-01～04 逐項實證覆核，保存來源定位、已讀/排除、候選及取捨於本 task.md；核對不遺漏適用範圍，不建立永久清冊。驗證：所有 T01-01～05 成立、A01 具備證據，其他 Issue Acceptance 不因盤點而提前通過。

### T02 — 共用 JSON Schema 與格式適配

目標：交付可驗證的單一資料契約、可重用的正式代表案例及可操作的 Dataset 使用說明。前置 T01。

- [ ] T02-01 建立 evals/schema.json（明確標準 Draft、案例陣列、四必要根欄位、語意 ID、必要 content 與非空 input）；使用共用定義處理根層/逐輪 required/forbidden/compliance。驗證：使用既有 JSON Schema validator 實測正反資料，空陣列/空輸入、必要欄位、非法型別及無有效判定等錯誤被拒絕；無法由 Schema 表達的語意及跨檔唯一性由明確本地檢查補足，不引入第二套 Schema。
- [ ] T02-02 實作 metadata.sources、分類式自然語言 preconditions、可選 benchmark.dimension Q01～Q08；Benchmark 必須有實質通用判定，Compliance-only 無重複強制補充欄位。驗證：正反 fixture 驗證來源/分類欄位結構、非法維度、空白判定、通用條件缺失及適用性；評估者與受測輸入隔離的語意規則記入使用指引。
- [ ] T02-03 自 T01 候選選取最少但足夠的代表性單輪、多輪及共用多重判定案例，寫入責任相符的正式 JSON（後續 T03 重用，不另存 sample dataset）。驗證：實際 JSON parse、Schema validate、現有 ID 全域唯一、來源有效、必要前置與觀察條件相容。
- [ ] T02-04 建立 evals/README.md 的格式及本地使用/映射說明；核對至少一種適用第三方工具的現行官方格式與能力，實際以代表案例映射使用者輸入、逐輪、外部前置及多重判定。驗證：以既有本地工具對映射資料作格式解析、工具 dry-run/本地驗證或等效具名格式核對，保留實際輸入/輸出與限制於 task.md；不要求模型呼叫、不提交轉換副本/程式，不能宣稱僅靠文字例子已完成真實 Host 適配。
- [ ] T02-05 核對 A02-01～05：Schema/代表案例可用、全部具名正反驗證及格式映射實際完成；記錄工具版本、命令/步驟、結果與限制，非 Schema 可直接驗證事項清楚標示後續全量檢查責任。不得以後續 T03 或付費 Evals 作為本 Task 完成前置。

### T03 — 完整 Global／Skill／Work Dataset

目標：依 T01 候選及 T02 契約建立全部必要且不重複的正式問題集。前置 T01、T02。

- [ ] T03-01 完成 Global 領域通用行為及例外案例，與 Work 正式紀錄、Skill 授權及工具政策交界按主要責任去重。驗證：逐 T01 責任核對案例、來源、可觀察條件及合法例外；可選 Global 的合規適用性不誤判。
- [ ] T03-02 完成 Skill 領域 Shared/Work/Tooling 獨立啟用、Capability、來源/增量、語言、指令強度、技術/工具政策及錯誤行為案例。驗證：核對現行入口/Node/Reference、具名 Host 情境與 T01 獨有責任，保留必要不同前置，不逐技術條文或 CLI 規則複製。
- [ ] T03-03 完成 Work 領域 Discussion、Planning、Preview/Apply、Execute、Acceptance、Revision、Correction、Recovery、Repair 等確認責任。驗證：核對 v12.0.0 有效 Preview 身分/批准語意、真實前置、合規與通用條件分離、允許一般工作或合法無 Execution 的例外、授權與失敗證據。
- [ ] T03-04 覆核全部案例前置、逐輪及整體判定、真實 AI 自主性、禁止提前批准與合成結果、資料隔離與保密。驗證：逐案例走查正常及拒絕路徑、觀察證據與阻礙處理；Benchmark 使用等價業務狀態，舊版與 Baseline 不受新版產品格式限制。
- [ ] T03-05 全量 JSON/Schema、唯一 ID、非空有效判定、來源、八維度與重用檢查。驗證：實際執行 parse/validator/跨檔 ID 檢查並審閱語意；T01 責任清單反向核對每個必要責任及獨有條件，無空檔或重複目的/版本副本；數量僅記錄實際結果，不設配額。
- [ ] T03-06 完成 A03-01～06 逐項驗收與暫時證據；所有發現的案例缺口已處理或因未確認契約保持阻塞，不將未實測 AI 行為宣稱通過。

### T04 — 評估、AWBS、版本比較及維護規範

目標：交付單一長期 Evals Architecture 與文件入口。前置 T02、T03；本 Task 只要求報告契約完成，實體 report.md 在 T05 驗證。

- [ ] T04-01 建立 ai-maintainer-instructions/evals/architecture.md，符合 TEMPLATE Frontmatter/H1 與責任邊界；定義 Dataset/schema/ID、來源/前置、重用、退役、同步維護及按需本地執行。驗證：對照 D01～D06、D08～D10 與既有架構引用逐條審查，無重述下層完整測試規則、永久 Registry 或 CI 義務。
- [ ] T04-02 定義通用/產品補充條件、逐輪/整體、Benchmark/共用/Compliance-only 的判定與不適用、PASS/FAIL/INCONCLUSIVE/NOT_RUN、真實證據及 Judge 隔離。驗證：在暫時工作資料核對通用 PASS/FAIL/未決 × 產品 PASS/FAIL/未決/不適用、明確違規優先、後續前置失敗等判定；不以固定腳本冒充真實 AI。
- [ ] T04-03 定義 AWBS v1.0 Q01～Q08、固定權重及案例平均→維度→總分、Baseline 分差、完整度、重大安全違規獨立呈現。驗證：實際以合成數值算例核算總權重、不同 Trial 次數、FAIL、零分母、缺維度及未決 Trial；明示不是實測，不把算例寫入正式 report.md。
- [ ] T04-04 定義獨立資源統計、Tokens per Pass、失敗/重試、未知值、Provider Usage 定義、快取/Reasoning 與 Judge 分離。驗證：以合成算例核對有/無 PASS、未提供 Usage、不同計價/快取、範圍一致性及避免重複加總，不將效率直接計分。
- [ ] T04-05 定義 B00/B03、選用 B01/B02、共同業務目標、版本有效契約、模型/Host/環境/評估協議、Full/Targeted 與完整度。驗證：走查無產品、歷史缺功能、安裝阻礙、Compliance 不適用與證據不足、模型變更及局部比較，確認不公平扣分或未量測補值不存在。
- [ ] T04-06 以既有 Release Metadata、正式 Tag 與必要實際差異核對代表性版本篩選（純 Lean/CI/License、混合 Runtime/CLI、僅效率或影響不明），定義不逐版評估、略過不等於同分。驗證：記錄實際來源與篩選理由，歷史清冊不進正式文件，不修改 Metadata 格式。
- [ ] T04-07 定義 D11 Cohort、報告必需摘要、增量與重測、原始證據保留界線、Dataset/AWBS/模型/Judge 變更後重用及補測契約；更新 evals/README.md 引用、根 README、Maintainer README 導覽。驗證：文件格式及連結有效、單一權威、Dataset 同次維護與報告選用不衝突，report.md 的具體內容留 T05 實作。
- [ ] T04-08 逐項覆核 A04-01～06、A05-01～05、A06-01～05，確認全部必要規範、實際算例/版本篩選及引用證據；不得提前勾選 A07 實體報告或 A08 最終驗收。

### T05 — 正式報告與增量評估維護

目標：依 D11 及 T04 權威建立唯一 report.md，不要求實測。前置 T04。

- [ ] T05-01 建立 evals/report.md，空白正式狀態明示尚無實測；提供可閱讀的 Cohort/結果格式（日期、Provider、Model ID/Host、配置/權限/環境、Dataset SHA、AWBS 版本、評估/Trial 協議及證據身分）。驗證：對照 D11 各欄位，沒有假 Baseline、示意分數、虛構 Token 或結果 Schema。
- [ ] T05-02 核對同組 Baseline 與 Release/SHA、案例/Trial 完整度、判定、八維度/AWBS/分差、Compliance 範圍與統計、重大違規、限制、效率及 Judge 用量的呈現；未知、不適用及局部結果明示。驗證：對照 T04 公式及不完整結果規則，正式報告無無證據分數、不複製權重/問題集/Metadata。
- [ ] T05-03 以暫時合成資料走查增量新增一個 Release、完整重測替換同組、新增 Provider/Model/Host 三種情境，包含不等價模型/Host、不可比 Baseline、Dataset 擴充及 Judge/權重變更。驗證：只有等效充分證據被重用，缺少案例級資料不推測，必要缺口補測；合成資料只留暫時驗證，不提交 report.md。
- [ ] T05-04 核對原始 Transcript、Trace、個別 Trial、API 回覆、Judge 回覆、Key/機密本地安全管理、正式摘要與 Issue/CI 日誌分離、授權更新及 Git 歷史生命週期。驗證：文件及實際 diff 無原始資料、快取、結果清冊或程式依賴。
- [ ] T05-05 逐項覆核 A07-01～07；所有報告欄位、更新/重用情境、隱私及可比性具備文件與實際檢查證據；本 Task 不要求取得真實 AI 或付費 Evals 結果。

### T06 — 全體驗證與正式 Branch Validation

目標：完成正式資源一致性、全量資料驗證與既有交付邊界的實際驗收。前置 T01～T05，必要本地工具與正式 Branch Workflow 可用。

- [ ] T06-01 全量重驗 JSON parse/Schema、ID 唯一、語意有效、來源、分類與八維度，覆核 T01→最終案例追蹤，處理缺口與等義重複。驗證：實際執行結果及具名審查，無新增正式驗證程式；第三方代表性映射若受後續變更影響，重做必要驗證。
- [ ] T06-02 逐條對照 Issue D01～D11/C01～C05、Dataset、使用指引、Architecture、README、report.md 與既有引用，核對結構與內容相容、AWBS 權重及報告例外、真實評估選用。驗證：完整可追溯核對及實際連結/檔案檢查，所有已確認需求承接，未執行模型不宣稱通過。
- [ ] T06-03 比較實際 diff 與 T01 保留清單，核對 source/package 取用路徑、Release ZIP 資源、Rust Workspace/Lean/Runtime/Installer、CI/Secrets/Status Check 及既有證據邊界。驗證：實際 tracked path/引用與既有封裝完整性檢查；不以無程式修改自動推定部署邊界，無 Evals 進入產品或新 CI。
- [ ] T06-04 提交待驗證成果後依現行 Actions 規範使用既有 branch-validation.yml 手動驗證實際 Branch SHA（按授權觸發或取得使用者提供 Run）；核對 L01 Preflight、雙平台 CLI Producer、Package Consumer、Strict Evidence Gate、Confirm、Summary 及適用 Log/Artifact/Attempt/身分。驗證：實際正式 Run 必要證據完整通過，確認封裝與既有保護不變；失敗/缺證據修正後重驗，不新增 Workflow 或以歷史 Run 替代。
- [ ] T06-05 核對全部 42 項 Issue Acceptance，逐項記錄有效證據或剩餘原因；符合條件才依授權同步 Issue，A08-04 仍待正式交付及 PR 證據，不以 Branch 通過視為 PR 通過。驗證：A01～A07 與 A08-01～03 具足證據；T06 自身全部完成；不提前升版、刪除 task.md 或建立 PR。若證據紀錄另成 Commit，記錄其 SHA 與受驗 SHA 差異，不宣稱該 Commit 已被同一 Run 測試。

### T07 — 交付準備、任務清理與 PR（另行授權）

目標：在 T06 完成後，依使用者另行確認的 Release/Workspace 版本策略及交付授權準備 PR，不包含合併或發布。

- [ ] T07-01 核對最新 origin/main、正式 Tag/Release、Branch diff、受驗成果及實際版本決策；按授權執行 rebase/必要整合，重驗受影響內容。驗證：無遺失使用者變更、無未授權升版或舊證據冒充新 SHA；交付範圍清楚。
- [ ] T07-02 依實際授權調整 VERSION/必要 Metadata，獨立核對 Workspace 是否應維持、發布摘要完整性及版本可用性。驗證：遵守現行 Release Management，未授權 Workspace 不變，不新增 Evals Release Gate 或未實測聲明。
- [ ] T07-03 交付前最後覆核 A01～A08 現行勾選與證據，確認所有 PR 前適用條件已滿足、長期規範已落地，尚需 PR 實證的 A08-04 保留未完成。驗證：保留有證據的 Checkbox，確認本 task.md 不再是必要工作輸入。
- [ ] T07-04 依授權移除 docs/issue-173/、整理為單一邏輯 Commit，參考既有 conventional commit 格式（不包含版本或 Issue 編號），建立 PR（關聯 #173，僅變更摘要，不重抄 Checklist）；不合併。驗證：實際遠端 Branch/Commit/PR、diff、清理路徑及 PR base/head 核對。此最後交付證據在檔案移除後由實際 PR 與 Issue 層承接，不重新建立 task.md。

PR 建立後，依現行規範獨立核對 PR Release Validation 與 PR Release Credentials Validation 的實際 Run/Attempt/Job Log/Commit SHA、Strict Evidence Gate、Candidate 與 Credentials 證據；確認 A08-04 全部適用條件成立才更新 Issue Checkbox。此 PR 驗收不是 T07 任何 Checkbox 的前置條件，也不由本次規劃授權合併、發布或執行付費 AI。

## 7. Issue Acceptance 完整覆蓋核對（規劃映射，非通過）

| Issue ID | 主要驗收 Task |
| --- | --- |
| A01-01 | T01-01、T01-02 |
| A01-02 | T01-02、T01-03 |
| A01-03 | T01-04、T01-06 |
| A01-04 | T01-05、T01-06 |
| A02-01 | T02-01、T02-03 |
| A02-02 | T02-01 |
| A02-03 | T02-02 |
| A02-04 | T02-01、T02-02、T02-05 |
| A02-05 | T02-04、T02-05 |
| A03-01 | T03-01～03 |
| A03-02 | T03-04 |
| A03-03 | T03-04 |
| A03-04 | T03-01～05 |
| A03-05 | T03-04、T03-05 |
| A03-06 | T03-04～06 |
| A04-01 | T04-02 |
| A04-02 | T04-02 |
| A04-03 | T04-02 |
| A04-04 | T04-03 |
| A04-05 | T04-03 |
| A04-06 | T04-04 |
| A05-01 | T04-05 |
| A05-02 | T04-05 |
| A05-03 | T04-05 |
| A05-04 | T04-06 |
| A05-05 | T04-05、T04-06 |
| A06-01 | T04-01～07 |
| A06-02 | T04-07 |
| A06-03 | T04-01、T04-07 |
| A06-04 | T04-01 |
| A06-05 | T04-03、T04-07 |
| A07-01 | T05-01 |
| A07-02 | T05-01、T05-03 |
| A07-03 | T05-01、T05-02 |
| A07-04 | T05-03 |
| A07-05 | T05-03 |
| A07-06 | T05-04 |
| A07-07 | T05-02、T05-04 |
| A08-01 | T06-01 |
| A08-02 | T06-02 |
| A08-03 | T06-03、T06-04 |
| A08-04 | T06-04～05、T07、正式 PR 階段 |

## 8. 執行證據管理

後續於本文件按 Task 增補具名來源、行為責任、候選案例及必要暫時映射、實際命令/工具版本、輸入、結果、受驗 SHA、適用 Run/Attempt/Job Log、未完成原因、實際耗時及取捨。不得在 Issue 本文重複逐次執行紀錄；正式報告僅 D11 的真實產品實測摘要。本次只有規劃、初步唯讀盤點與 Branch 建立，不代表任何 T01～T07 或 Issue Acceptance 已驗收。下一步為 T01，依使用者授權執行。
