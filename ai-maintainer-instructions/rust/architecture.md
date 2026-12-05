---
name: Rust Workspace 架構規範
description: 維護 Rust Workspace 的領域、crate、公開契約、資料流、交易、模組及測試時適用；無關的純文件變更不適用。
metadata:
  tags:
    - rust-architecture
    - crate-boundaries
---

# Rust Workspace 架構規範

## 1. 架構定位

本文件定義 Rust Workspace 的目標架構、職責、依賴方向、資料權威及必要約束，作為開發、重構及審查依據，不描述目前實作的完成程度。

## 2. 領域架構

| 領域 | 職責與邊界 |
| --- | --- |
| AI／Host | 啟用 Skill、選取 Instruction、管理上下文、決定工作順序及下一步、授權與執行外部工具、觀察結果並提出驗收結論；不以未保存的回報改變 Work 正式狀態。 |
| Work | 管理正式紀錄、關聯、狀態與歷史；不接管外部工作流程、指令路由、上下文選取、工具授權、執行或驗收決策。 |
| Skill | 提供通用 Instruction 按需探索、祖先解析、載入、來源驗證、去重、組合及增量載入；不決定語意適用性或管理 Work 正式紀錄。 |
| common/contract-core | 提供共用標準 JSON Schema、Registry 建立／查詢、Scaffold、欄位探索、型別化投影、集合選取及結構驗證；不持有領域契約、業務驗證、領域 Parser 或 Host Routing／授權權威。 |

Work 與 Skill 為獨立 Rust 領域，各自提供 CLI 公開入口。移除 Tooling Rust 領域及 `skill-api`，Skill 新增 `skill-cli`、`skill-flow`；Tooling 仍為獨立 Runtime Skill。Work 與 Skill 不得直接或間接依賴對方的任何 Library Crate（含 build、dev、重新匯出），亦不以彼此 CLI 作為內部流程依賴；Host 經公開 CLI 協作。兩領域可依實際責任使用 `common` 的通用能力，common 不得反向依賴領域或形成跨領域資源、契約或執行依賴。

```mermaid
flowchart LR
    Host["AI／Host"] --> Work["work CLI"]
    Host --> Skill["skill CLI"]
    Work --> Core["common/contract-core"]
    Skill --> Core
```

Work 驗證正式紀錄的格式、來源與關聯、版本、保存完整性及狀態規則，保存原始需求、確認決策、外部回報及驗收結論；外部執行、AI 審查及指定使用者確認須有明確來源。Work 不自行判斷外部執行真實性或外部驗收是否通過；正式紀錄操作限制不等同 Host 工具授權。移除強制 Hierarchy Selection、Instruction Selection、Skill Selection 正式綁定、衍生指紋與 Routing Catalog；正式需求中指定的技術或規範限制仍須保存，實際使用來源可作為必要證據。

Work 正式狀態與歷史查詢以已保存的正式紀錄為唯一權威。Host 自主選擇 Discussion／TASK／Preview 關聯及工作順序；每個正式 TASK 至少關聯一個固定版本 Discussion，與兩層驗收分離。Work 提供有界 Status、各正式領域 List/Get、版本查詢、正式關聯篩選及集合選取；透過 Core 共用 Schema 探索與型別化投影，按需讀取正式資料及計算必要 Derived Fields，不自動展開關聯、不新增持久化快取。查詢 CLI 採 Compact JSON，正式及 Preview 儲存採 Pretty JSON；不以衍生狀態取代原紀錄。正常業務的已發布正式歷史不可覆寫，目前狀態依領域契約更新，錯誤結果以新增修正紀錄處理；授權離線修復僅依本節獨立限制執行。Work 管理 Discussion、TASK、Execution、Attempt、Requirement／TASK Acceptance、Revise 及 Correction，各紀錄的職責與規則見 [Skill 架構](../skills/architecture.md) 第 4 節；外部檔案由 Host 管理，必要資訊經 Discussion 保存，不將外部資訊冒充使用者確認證據。Work 不提供版本式資料 Migration，也不支援舊版 CLI、Schema 或資料格式；提供無持久化副作用的現行 Record 契約、單筆驗證及完整性 Digest 封裝能力。Host 經授權在離線副本執行資料修復、備份及替換，不得將 Seal 視為批准或正常正式寫入。Skill 的指令操作不建立或變更 Work 正式紀錄，失效來源僅影響相依操作。

Skill 使用統一 Root／Node／Reference 階層模型及文件格式契約，每個採用指令階層的 Skill 只有直接位於其 `instructions/` 的單一 Root；Work 的 Task、Execute 為子節點，不保留 Work 的 general 特殊 Root、模式專屬 Root 或 Workflow 專屬載入機制。普通 Runtime 探索只讀直接子節點 Metadata，不全樹掃描或建立持久化 Metadata Index。按選取集合解析完整祖先、適用 Reference 與 Module，驗證來源、去重與增量載入；集合異動須重新驗證完整候選，不強制 SHA 或 Fingerprint。

Skill 提供 Shared Bootstrap／選用 Module 的通用來源驗證與載入能力。Shared 及每個啟用的 Skill 各自具備明確合法來源邊界，Shared 不屬於 Skill 指令樹；僅接受同一有效安裝的 Shared 資源與指定的 Skill 來源，受管理來源均須為實體檔案與目錄，拒絕包含邊界內 Alias 的連結；Module／Reference 不得跨界，其他 Skill 按 Host 啟用分別處理。同一有效 Shared 來源可跨 Skill 去重及增量重用，不建立跨 Skill 的繼承、持久化上下文或正式選取權威。Host 負責初始入口解析、適用性、語意衝突與上下文切換；Rust 提供確定性事實及驗證，不接管 Host 的語意決策。共用文件契約及 Runtime 使用規則遵循 [Skill 架構](../skills/architecture.md)。

Work CLI 與 Skill CLI 作為共用 Runtime 資源安裝，與 Work、Tooling Markdown Skill 及 Shared 共用 Markdown 資源分離，不由 Skill 專屬目錄持有 binary；部署責任遵循 [Installer 架構](../release/installer-architecture.md)。

## 3. 分層架構

### 3.1 分層職責

Work 與 Skill 均採 CLI、Flow、Feature、Operations、Infrastructure、Model 六個分層 Crate，遵循相同職責、依賴方向與 Port／Adapter 規範；不另設領域 API Crate。

| 分層 | 職責 |
| --- | --- |
| Model | 資料型別、公開資料形狀及型別基本不變條件。 |
| Operations | 不依賴外部系統的純規則、跨欄位驗證及衍生運算。 |
| Feature | 業務用例、決策、狀態、政策及所需 Port。 |
| Infrastructure | 技術事實、外部資源操作及 Adapter 實作。 |
| Flow | 本領域用例的編排或委派、流程脈絡傳遞。 |
| CLI | 公開入口、輸入輸出邊界、依賴組裝及公開錯誤映射。 |

依責任而非函式是否純粹決定分層；特定用例的業務決策可留在 Feature，不強制將所有純函式移至 Operations。

所有 Work／Skill 公開業務命令遵循 CLI → Flow → Feature Use Case，不得繞過 Flow；單一 Use Case 可由 Flow 直接委派，不增加空轉層。各 CLI 的 Help、參數解析及純公開契約查詢屬入口職責，不為形式新增業務用例。

### 3.2 Crate 依賴矩陣

以下為 Work、Skill 各自允許直接依賴的同領域 Crate。未列出的同領域依賴不允許，只加入實際需要的依賴。

| Crate 分層 | 允許直接依賴的同領域分層 |
| --- | --- |
| Model | 無 |
| Operations | Model |
| Feature | Model、Operations |
| Infrastructure | Model、Operations、Feature |
| Flow | Model、Feature |
| CLI | Model、Flow、Infrastructure |

Flow 不直接呼叫 Operations 或 Infrastructure。重新匯出、測試、build-dependencies 及 dev-dependencies 不得繞過依賴方向及領域邊界。

### 3.3 Port／Adapter

Feature 依業務需要定義 Port，透過 Port 使用外部能力，不直接依賴 Infrastructure。Infrastructure 實作 Port，由 CLI 組裝及注入；Infrastructure 可使用 Operations 的純規則處理技術資料，但不接管業務授權、交易內容、狀態政策或反向呼叫 Feature 取得業務決策。Work 的 SHA-256 與 Approval Digest 純運算由 Operations 統一提供，正式 FsStore 與測試 MemoryStore 使用同一實作；Record Envelope 的純封裝及 Digest 核對由 Operations 共用；Infrastructure 負責正式檔案的完整性驗證、身分與版本、檔案鎖及原子發布。Record Validate／Seal 不依賴 Store，不提供正式資料寫入或 Approval Digest。Infrastructure 內部技術操作不強制抽象化。

```mermaid
flowchart LR
    CLI["Work／Skill CLI"] --> Flow
    Flow --> Feature["Feature Use Case"]
    Feature --> Operations
    Operations --> Model
    Feature --> Port["Feature Port"]
    Infrastructure -.實作.-> Port
    CLI -.組裝與注入.-> Infrastructure
```

圖示為公開業務路徑與組裝關係，完整 Crate 依賴以矩陣為準。

## 4. 公開契約與資料流

1. 各領域持有自身公開契約、Rust 型別、驗證及命令樹的權威。公開 Rust Model、Serde、Doc Comment 為資料結構權威，由 Schemars 產生標準 JSON Schema；必要 Example 與 Scaffold 契約歸屬各領域 Model，命令樹、Parser 與 Help 歸屬 CLI。各 CLI 僅提供自身契約的 List、Describe、Scaffold 查詢，使用 `contract-core` 共用能力；命令 List 提供指令及用途摘要，Describe 提供指定 Command／Contract 完整自包含的標準 JSON Schema 及必要 Example；Scaffold 按需生成結構。Work 領域 List 另提供 ID 及 Schema-derived 欄位資訊。Core 可用明確的共用 Struct、Trait 及標準 Schema Keyword 型別；Work／Skill 依契約組合資料、實作行為，僅需同層欄位時使用 Serde flatten，不另維護領域 Schema 或舊格式轉換。不建立獨立 Contract CLI、API 或跨領域集中式 Registry。contract-core 不接管領域 Parser，不在建置或 Runtime 直接讀取其他領域資源，不持有第二份領域契約。
2. 公開 JSON 於入口解析為明確 Rust Model 型別，各層傳遞型別化請求及結果，於公開邊界轉換輸出。Rust Workspace 所有 Crate（含 Infrastructure、contract-core、建置與測試程式）均禁止使用 `serde_json::Value`，不提供例外；通用 JSON 處理也須使用明確型別，不得以其他無明確資料契約的動態型別規避。
3. 公開命令、Parser、Help、CLI 查詢、Schema ID、Serde 欄位及字面值、Registry、Example 與 Scaffold 須一致，避免重複維護相同定義。Schema ID 依領域管理並保持明確識別；資源引用與 Schema 內部引用遵守各自有效契約。不得強制 Metadata 驅動 Parser 或 Help，不限制具體型別名稱、資源檔案路徑或一致性實作方式。契約查詢不代替業務驗證或批准，Generated Request 不得由呼叫端自行以 Scaffold 或 Example 代替正式產生流程。
4. 錯誤依呼叫邊界向上傳遞及轉換，下層不得依賴上層錯誤型別。Model 表達型別錯誤，Operations 表達純規則錯誤，Infrastructure 表達技術失敗並依 Port 契約回傳，Feature 賦予業務語意，Flow 補充流程脈絡，CLI 映射公開錯誤契約（如 exit code、reason_code）。不強制每層建立獨立錯誤型別。

### 4.1 CLI 探索與查詢能力

1. README 僅說明產品、安裝與使用情境，不列 CLI 命令、參數或操作步驟。CLI 架構由本文件說明，Host 使用責任由 [Skill 架構 §3.5](../skills/architecture.md#35-cli-契約) 說明；實際介面以同一安裝的 Help 與公開契約為準，不另維護完整命令手冊。
2. Work 與 Skill 均提供 `--help`、`list`、`describe --command`、`describe --contract` 及 `scaffold --contract`。命令探索須讓 Host 取得名稱、用途、參數、必要條件、Request／Response 契約與結構範例；資料契約提供標準 JSON Schema。Scaffold 只用於允許由呼叫端建立的 Request，不產生正式證據或批准。
3. Work 的 `status` 提供有界統計；六種正式 Record 的 `list` 提供 ID／可查欄位及適用關聯篩選，`get` 支援多 ID、固定或歷史 Version、欄位投影及集合選取。`--fields all` 僅包含 Stored Fields；必要 Derived Fields 須明確指定，且僅正式最新版本可查。各集合識別及順序規則由 Schema Doc Comment 與公開契約探索，不由 Host 猜測。
4. `task-preview list/get/save/apply` 提供候選探索、審查、保存及批准後發布。Get 固定 ID／Digest、不提供 Version／Status；明確要求的 `derived.conflict` 與 `derived.changes` 分別提供衝突及異動欄位，固定版本的原值與證據另依正式引用查詢。Save 不發布正式 TASK；Apply 的確切 Digest、CAS 與部分發布恢復遵循第 5 節。
5. 離線修復使用 `record validate`、`record seal` 及現行 Record 契約；兩者不存取 Store、不寫檔、不授予批准。Validate 提供單筆有效性、Digest 與可定位的診斷；Seal 成功回應的 `data` 是完整 Record Envelope，Host 須另行保存至隔離副本。必要固定版本、引用與歷史使用正式 Record 查詢驗證；查詢成功不證明完整資料集一致性或外部證據真實，Digest 不一致亦不等同舊資料遭竄改。

## 5. 交易與資料一致性

1. Feature 決定單筆正式紀錄、必要 Precondition 與候選；RecordStore 直接接收紀錄及 Precondition，不提供多筆寫入或額外寫入計畫型別。Infrastructure 僅執行互斥、原子寫入及回讀，不修改業務內容。
2. 每次只原子發布一個新版本；Work Root 的 lock 與單一 write.tmp 由 Infrastructure 管理，暫存與正式目標須位於相同檔案系統。保留版本、相依完整性與 Digest 驗證，禁止覆寫既有版本。發布前失敗不得產生正式版本，遺留暫存檔在後續寫入時於鎖內清理；發布後失敗不得刪除已發布版本或回報未確認成功。Windows／macOS 維持一致的原子不覆寫語意。
3. TASK Preview Save／Review／Apply 以獨立 Preview ID 及 SHA-256 Approval Digest 綁定整體 Canonical Candidate、明確實際 Reviewed Dependencies（含不存在及相關集合）；Record Digest 及 Approval Digest 語意分離。Correction 沿用獨立候選批准契約。Feature 在 Save 產生並驗證候選、實際 reviewed dependencies、相關集合及安全發布順序；保存後由 Host 審查並取得確切 Digest 的獨立批准，Port 表達固定型別條件；Infrastructure 於同一短鎖重讀、核對候選、版本、集合、單筆發布與 Readback，不接管規劃／授權語意。禁止過時批准與強制覆寫。
4. 整體計畫須 Preflight，逐筆原子發布並維持合法依賴。失敗停止，不回滾；以正式狀態與精確 expected-before／approved-after 恢復，允許計畫內相依異動，不允許外部相關衝突。Preview 安全儲存、替換及完成後清理均使用 CLI／CAS；不另存發布進度、Journal、持久化圖或 Cache。
5. 不因寫入或資料一致性需求，強制所有操作使用 Preview／Apply、通用交易框架；Work 不提供獨立復原指令或舊版交易 Migration。個別 TASK Acceptance 保存實際引用的 prerequisite TASK 版本，由 Feature 對已完成成果、歷史實質異動及相關驗收／修正證據進行有效性與集合一致性檢查；未引用該成果的結論不因其版本變動一律失效。Host 負責尚未確定的間接語意影響，不增加批准或修正 Registry。

## 6. 模組與測試

每個 Crate 按用途組織目錄，依實際需求建立。

| 位置 | 職責 |
| --- | --- |
| `src/` | 正式程式碼及就近的單元測試。 |
| `resources/` | 正式契約、Schema、Example 及執行時靜態資源。 |
| `tests/` | 整合測試及測試專用輔助程式。 |
| `Cargo.toml` | Crate 定義及依賴。 |

1. 模組按功能與職責組織；多檔模組以 `foo.rs` 搭配 `foo/` 子目錄組織，不使用 `foo/mod.rs`；單檔足夠時不強制拆分。單元測試一律置於 `foo/tests.rs`，由 `foo.rs` 以 `#[cfg(test)] mod tests;` 宣告，不內嵌 `mod tests { ... }`；Crate 根的單元測試置於 `src/tests.rs`。`tests/` 下每個直接的 `.rs` 檔為獨立測試目標，多檔整合測試的共用輔助程式與子模組置於 `tests/<name>/mod.rs`，避免被視為獨立測試目標。不為形式新增模組或 Crate。
2. 僅公開上層實際需要的 Use Case、Port 及型別，不為測試擴大公開 API。單元測試就近放置；跨 Crate 整合測試置於可合法組合受測依賴的上層，所有測試依賴均遵守架構矩陣。
3. 不使用獨立 Fixture 檔案或 `fixtures/` 目錄；所有測試資料、輸入與預期結果由測試程式定義及建立，可使用具明確型別的測試專用輔助函式共用資料。需要檔案或專案樹時，由測試程式建立獨立暫存資料；不得將測試專用資料移入正式資源以規避限制。
4. 測試須可重現，不依賴未受控制的時間、亂數或外部環境。測試資料隨有效的現行契約維護，只驗證現行契約，不測試舊版 CLI、Schema 或資料格式的相容性；具業務、安全或邊界價值的案例依現行語意定義。不得只為使測試通過而修改預期結果。
5. 驗證架構分層、跨領域隔離、公開契約一致性、正式資料與交易完整性、單一 Root 階層、Shared 與 Skill 來源隔離驗證及共用來源去重、增量載入；同步清除不再適用的舊架構測試與資源，不得以保留空殼或降低有效驗收規則替代重構。支援平台的實際 binary 與安裝整合依 Installer 契約驗證。

### 6.1 測試責任

| Owner | 必要驗證 |
| --- | --- |
| Contract Core | 通用 Schema／Registry／Projection／Selection 引擎及錯誤邊界。 |
| Model | 型別、Serde 形狀、Parser 與型別基本不變條件。 |
| Operations | 純規則與完整業務矩陣。 |
| Feature | Use Case／Port 互動、Store 狀態及歷史、批准／寫入邊界。 |
| Infrastructure | 真實 IO／Path／Link／Lock、交易、完整性與復原。 |
| Flow | 用例組合、脈絡及錯誤映射，不完整重測 Feature 規則。 |
| CLI | 實際 Parser／Wire／Exit、領域宣告與代表性跨層整合。 |
| Architecture Guard | 現行領域／分層依賴及型別限制，含守衛自身正反向回歸。 |

1. 精簡以相同輸入語意、實際 Assertion 及下層承接證據為準；先補缺口，再移除完整重複矩陣。上層保留自身新增風險，不以 generic 引擎正確代替實際領域宣告、Serde／handler 或真 subprocess。
2. Windows/macOS 的共通 Link 測試使用同名 Identity 與等效檔案／目錄拒絕斷言；Windows Junction／File Symbolic Link 與 macOS file/directory symlink 必須真實建立。能力或權限不足須明確失敗並保留診斷，不以 return／ignore／Silent Skip 通過。
3. 持續清理沒有現行價值的歷史名稱黑名單、重複 Setup、Helper、參數及斷言；無完整承接證據者保留。不得為減量門檻、固定測試數量或形式覆蓋比例改變有效驗證，不建立永久測試 Registry。
4. Workspace 的完整編譯、Discovery、Execution、Doc 及跨平台 Evidence 契約由 [Actions 驗證規範](../github/actions/validation.md) 定義；本節只定義測試責任，不重複 CI 編排。
