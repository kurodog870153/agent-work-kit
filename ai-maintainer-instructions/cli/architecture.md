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

1. 本文件定義 Rust Workspace 的目標架構、職責、依賴方向、資料權威及必要約束，作為開發、重構及審查依據，不描述目前實作的完成程度。

## 2. 領域架構

| 領域 | 職責與邊界 |
| --- | --- |
| AI／Host | 啟用 Skill、選取 Instruction、管理上下文、決定工作順序及下一步、授權與執行外部工具、觀察結果並提出驗收結論；不以未保存的回報改變 Work 正式狀態。 |
| Work | 管理正式紀錄、關聯、狀態與歷史；不接管外部工作流程、指令路由、上下文選取、工具授權、執行或驗收決策。 |
| Skill | 提供通用 Instruction 按需探索、祖先解析、載入、來源驗證、去重、組合及增量載入；不決定語意適用性或管理 Work 正式紀錄。 |
| common/contract-core | 提供共用 Schema 生成與驗證、契約探索、型別化根欄位投影及公開回應封裝；不持有領域契約、業務驗證、領域 Parser 或 Host Routing／授權權威。 |

### 2.1 領域邊界與依賴

1. Work 與 Skill 為獨立 Rust 領域，各自提供 CLI 公開入口。
2. 移除 Tooling Rust 領域及 `skill-api`；Skill 新增 `skill-cli`、`skill-flow`。Tooling 仍為獨立 Runtime Skill。
3. Work 與 Skill 不得直接或間接依賴對方的任何 Library Crate（含 build、dev、重新匯出），也不以彼此 CLI 作為內部流程依賴；Host 經公開 CLI 協作。
4. 兩領域可依實際責任使用 `common` 的通用能力；common 不得反向依賴領域，或形成跨領域資源、契約及執行依賴。

```mermaid
flowchart LR
    Host["AI／Host"] --> Work["work CLI"]
    Host --> Skill["skill CLI"]
    Work --> Core["common/contract-core"]
    Skill --> Core
```

### 2.2 Work 領域

1. 驗證正式紀錄的格式、來源與關聯、版本、保存完整性及狀態規則；保存原始需求、確認決策、外部回報及驗收結論。
2. 外部執行、AI 審查及指定使用者確認須有明確來源。Work 不自行判斷外部執行真實性或外部驗收是否通過；正式紀錄操作限制不等同 Host 工具授權。
3. 不建立強制 Hierarchy Selection、Instruction Selection、Skill Selection 正式綁定、衍生指紋或 Routing Catalog。正式需求指定的技術或規範限制仍須保存，實際使用來源可作為必要證據。
4. 正式狀態與歷史查詢以已保存的正式紀錄為唯一權威；Host 自主選擇 Discussion／TASK／Preview 關聯及工作順序。
5. 每個正式 TASK 至少關聯一個固定版本 Discussion，並與兩層驗收分離。
6. 查詢提供有界 Status、各正式領域 List/Get、版本查詢、正式關聯篩選及根欄位選取；透過 Core 共用契約探索與型別化投影，按需讀取正式資料及計算必要 Derived Fields，不自動展開關聯，也不新增持久化快取。
7. 查詢 CLI 採 Compact JSON，正式及 Preview 儲存採 Pretty JSON；不以衍生狀態取代原紀錄。
8. 已發布的正式歷史不可覆寫，目前狀態依領域契約更新，錯誤以新增修正紀錄處理；授權離線修復僅依本節獨立限制執行。
9. 管理 Discussion、TASK、Execution、Attempt、Requirement／TASK Acceptance、Revise 及 Correction，各紀錄的職責與規則見 [Skill 架構](../skills/architecture.md) 第 4 節。
   1. 外部檔案由 Host 管理，必要資訊經 Discussion 保存，不將外部資訊冒充使用者確認證據。
10. Work CLI 提供 Execution 寫入、型別化結果及正式資料查詢。Host 依 Execute 決定何時保存並確認實際結果，並負責真實授權、證據與恢復判斷。TASK 完成沿用有效驗收及前置成果條件，允許沒有 Execution 的合法歷史。
11. 不提供版本式資料 Migration，也不支援舊版 CLI、Schema 或資料格式；提供無持久化副作用的現行 Record 契約、單筆驗證及完整性 Digest 封裝能力。
12. Host 經授權在離線副本執行資料修復、備份及替換；不得將 Seal 視為批准或正常正式寫入。
13. Skill 的指令操作不建立或變更 Work 正式紀錄；失效來源僅影響相依操作。

### 2.3 Skill 領域

1. 使用統一 Root／Node／Reference 階層模型及文件格式契約；每個採用指令階層的 Skill，只有直接位於其 `instructions/` 的單一 Root。
2. Work 的 Task、Execute 為子節點；不保留 general 特殊 Root、模式專屬 Root 或 Workflow 專屬載入機制。
3. 普通 Runtime 探索只讀直接子節點 Metadata，不全樹掃描，也不建立持久化 Metadata Index。
4. 按選取集合解析完整祖先、適用 Reference 與 Module，並驗證來源、去重及增量載入；集合異動須重新驗證完整候選，不強制 SHA 或 Fingerprint。
5. Skill 提供 Shared Bootstrap／選用 Module 的通用來源驗證與載入能力。Shared 不屬於 Skill 指令樹；Shared 與每個啟用的 Skill 各自具備明確合法來源邊界。
6. 只接受同一有效安裝的 Shared 資源與指定的 Skill 來源；受管理來源均須為實體檔案與目錄，拒絕包含邊界內 Alias 的連結。Module／Reference 不得跨界，其他 Skill 按 Host 啟用分別處理。
7. 同一有效 Shared 來源可跨 Skill 去重及增量重用；不建立跨 Skill 的繼承、持久化上下文或正式選取權威。
8. Host 負責初始入口解析、適用性、語意衝突與上下文切換；Rust 提供確定性事實及驗證，不接管 Host 的語意決策。
9. 共用文件契約及 Runtime 使用規則遵循 [Skill 架構](../skills/architecture.md)。

### 2.4 部署

1. Work CLI 與 Skill CLI 作為共用 Runtime 資源安裝，與 Work、Tooling Markdown Skill 及 Shared 共用 Markdown 資源分離，不由 Skill 專屬目錄持有 binary。
2. 部署責任遵循 [Installer 架構](../release/installer-architecture.md)。

## 3. 分層架構

### 3.1 分層職責

1. Work 與 Skill 均採 CLI、Flow、Feature、Operations、Infrastructure、Model 六個分層 Crate，遵循相同職責、依賴方向與 Port／Adapter 規範；不另設領域 API Crate。

| 分層 | 職責 |
| --- | --- |
| Model | 資料型別、公開資料形狀及型別基本不變條件。 |
| Operations | 不依賴外部系統的純規則、跨欄位驗證及衍生運算。 |
| Feature | 業務用例、決策、狀態、政策及所需 Port。 |
| Infrastructure | 技術事實、外部資源操作及 Adapter 實作。 |
| Flow | 本領域用例的編排或委派、流程脈絡傳遞。 |
| CLI | 公開入口、輸入輸出邊界、依賴組裝及公開錯誤映射。 |

2. 分層依責任決定，而非函式是否純粹。特定用例的業務決策可留在 Feature，不強制將所有純函式移至 Operations。
3. 所有 Work／Skill 公開業務命令遵循 CLI → Flow → Feature Use Case，不得繞過 Flow；單一 Use Case 可由 Flow 直接委派，不增加空轉層。
4. 各 CLI 的 Help、參數解析及純公開契約查詢屬入口職責，不為形式新增業務用例。

### 3.2 Crate 依賴矩陣

1. 下表為 Work、Skill 各自允許直接依賴的同領域 Crate；未列出的同領域依賴不允許，只加入實際需要的依賴。

| Crate 分層 | 允許直接依賴的同領域分層 |
| --- | --- |
| Model | 無 |
| Operations | Model |
| Feature | Model、Operations |
| Infrastructure | Model、Operations、Feature |
| Flow | Model、Feature |
| CLI | Model、Flow、Infrastructure |

2. Flow 不直接呼叫 Operations 或 Infrastructure。
3. 重新匯出、測試、build-dependencies 及 dev-dependencies 不得繞過依賴方向及領域邊界。

### 3.3 Port／Adapter

1. Feature 依業務需要定義 Port，透過 Port 使用外部能力，不直接依賴 Infrastructure。
2. Infrastructure 實作 Port，由 CLI 組裝及注入。
3. Infrastructure 可使用 Operations 的純規則處理技術資料，但不接管業務授權、交易內容、狀態政策，也不反向呼叫 Feature 取得業務決策。
4. Work 的 SHA-256 與 Approval Digest 純運算由 Operations 統一提供，正式 FsStore 與測試 MemoryStore 使用同一實作。
5. Record Envelope 的純封裝及 Digest 核對由 Operations 共用；Infrastructure 負責正式檔案的完整性驗證、身分與版本、檔案鎖及原子發布。
6. Record Validate／Seal 不依賴 Store，不提供正式資料寫入或 Approval Digest。
7. Infrastructure 內部技術操作不強制抽象化。
8. 使用 Work Store 的公開命令必須接收 `--project-root`。
   1. CLI 集中驗證已存在且可使用的專案目錄，解析實體 Project Root，並以其直接子目錄 `.work` 組裝 FsStore。
   2. CLI 接受以呼叫端 CWD 解析的合法相對路徑，直接傳入 `.work` 或其等價路徑等無效目錄輸入回傳 `invalid_request`。
   3. 不得提供舊旗標別名、環境變數、CWD 預設值或自動搜尋祖先／Git Root。
   4. FsStore 接收解析後的 Data Root。
9. 下圖呈現公開業務路徑與組裝關係，完整 Crate 依賴以矩陣為準。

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

## 4. 公開契約與資料流

### 4.1 契約權威

1. 各領域持有自身公開契約、Rust 型別、驗證及命令樹的權威。
2. 資料結構以公開 Rust Model、Serde、Doc Comment 為權威，由 Schemars 產生供結構驗證及探索使用的 Schema。
3. 命令樹、Parser 與 Help 歸屬 CLI。
4. 各 CLI 使用 `contract-core` 組合本領域的命令探索與實際型別所宣告的契約連結。
5. Core 可用明確的共用 Struct、Trait 及標準 Schema Keyword 型別；Work／Skill 依契約組合資料、實作行為，同層欄位可使用 Serde flatten。
6. 不得另維護領域 Schema、舊格式轉換、獨立 Contract CLI、API 或跨領域集中式 Registry。
7. contract-core 不接管領域 Parser，不在建置或 Runtime 直接讀取其他領域資源，也不持有第二份領域契約。

### 4.2 型別化資料流

1. 公開 JSON 於入口解析為明確 Rust Model 型別；各層傳遞型別化請求及結果，於公開邊界轉換輸出。
2. Rust Workspace 所有 Crate（含 Infrastructure、contract-core、建置與測試程式）均禁止使用 `serde_json::Value`，不提供例外。
3. 通用 JSON 處理也須使用明確型別，不得以其他無明確資料契約的動態型別規避。
4. Work CLI 以 `--request` 接受檔案路徑。傳入 `-` 時，從 stdin 讀到 EOF。命令以相同方式解析和驗證兩種來源的 Request。Host 的傳輸選擇見 [Skill 架構 §3.5](../skills/architecture.md#35-cli-契約)。

### 4.3 識別與一致性

1. 公開命令、Parser、Help、探索結果、契約 ID、Serde 欄位及字面值須一致，避免重複維護相同定義。
2. Contract ID 由實際型別宣告且保持穩定，同一 CLI 內須唯一；Object ID 由 CLI 回傳。
3. 不得強制 Metadata 驅動 Parser 或 Help，也不限制具體型別名稱、資源檔案路徑或一致性實作方式。
4. Generated Request 必須經正式產生流程；業務驗證及批准遵守正式操作契約。
5. Registry 的每個參數宣告至少須有一個旗標，涵蓋單值、布林開關及可重複參數。建立 Registry 時以 `missing_argument_flag` 拒絕缺少旗標的宣告；Describe 取第一個旗標作為公開名稱。

### 4.4 錯誤

1. 錯誤依呼叫邊界向上傳遞及轉換；下層不得依賴上層錯誤型別。
2. 各層語意：Model 表達型別錯誤。
   1. Operations 表達純規則錯誤。
   2. Infrastructure 表達技術失敗並依 Port 契約回傳。
   3. Feature 賦予業務語意。
   4. Flow 補充流程脈絡。
   5. CLI 映射公開錯誤契約（如 exit code、reason_code）。
3. 不強制每層建立獨立錯誤型別。

### 4.5 CLI 探索與查詢能力

1. README 只說明產品、安裝與使用情境，不列 CLI 命令、參數或操作步驟。
2. CLI 架構由本文件說明，Host 使用責任由 [Skill 架構 §3.5](../skills/architecture.md#35-cli-契約) 說明；實際介面以同一安裝的 Help 與公開契約為準，不另維護完整命令手冊。
3. Work 與 Skill 的 `--help` 提供操作入口；`list` 回傳完整 leaf command 名稱及用途。
4. Describe 每次指定一個 Command、Contract 或 Object：
   1. Command 說明參數、必要條件、唯讀性、副作用及關聯契約 ID。
   2. Contract／Object 說明有效的結構與欄位，並以實際 Object ID 連結巢狀定義。
5. 公開型別化回應共用 TypedData 封裝：`data.schema` 識別實際資料契約，`data.value` 保存該契約的值；正式檔案與 Preview 的資料形狀及 Digest 規則依各自契約。
6. Work 的 `status` 提供有界統計。
7. 正式 Record 的 `list` 提供 ID 及適用關聯篩選。
   1. `get` 支援選取多個精確 ID、固定或歷史 Version 及根欄位選取，巢狀值完整回傳。
   2. 正式 Record 與 Preview get 的 `all` 為普通 ID。
   3. 需要全量時先 list，再按回傳 ID 查詢。
8. `--fields all` 僅包含 Stored Fields；必要 Derived Fields 須明確指定，且僅正式最新版本可查。
9. 欄位與關聯篩選以命令契約為準。
10. `task-preview list/get/save/apply` 提供候選探索、審查、保存及批准後發布。
11. Preview Get 依 ID 查詢，必要時核對 Digest，透過根欄位 `derived` 取得完整衝突及異動資訊；固定版本的原值與證據另依正式引用查詢。
12. Preview Save 依現行 Draft 契約產生工作候選；正式發布使用 Apply，確切 Digest、CAS 與部分發布恢復遵循第 5 節。
13. 離線修復使用 `record validate`、`record seal` 及現行 Artifact 契約；兩者不存取 Store、不寫檔、不授予批准。
14. Validate 提供單筆有效性、Digest 與可定位的診斷。
15. Seal 成功時以 `data.schema` 回傳實際 Artifact ID，`data.value` 為完整 Record Envelope，由 Host 另行保存至隔離副本。
16. 必要固定版本、引用與歷史使用正式 Record 查詢驗證；查詢成功不證明完整資料集一致性或外部證據真實，Digest 不一致亦不等同舊資料遭竄改。

## 5. 交易與資料一致性

### 5.1 寫入職責

1. Feature 決定單筆正式紀錄、必要 Precondition 與候選。
2. RecordStore 直接接收紀錄及 Precondition，不提供多筆寫入或額外寫入計畫型別。
3. Infrastructure 只執行互斥、原子寫入及回讀，不修改業務內容。

### 5.2 原子發布

1. 每次只原子發布一個新版本。
2. Store 在 Project Root 的 `.work/` 管理正式紀錄、TASK Preview、`lock` 和 `write.tmp`。原子發布要求 `write.tmp` 與發布目標位於同一檔案系統。正常清理保留 `lock`。
   1. Host 負責建立、驗證及清理 `.work/tmp/`。完整路徑與管理責任見 [Skill 架構 §4.2](../skills/architecture.md#42-正式資料邊界)。
3. 保留版本、相依完整性與 Digest 驗證，禁止覆寫既有版本。
4. 發布前失敗不得產生正式版本；遺留暫存檔在後續寫入時於鎖內清理。
5. 發布後失敗不得刪除已發布版本，也不得回報未確認的成功。
6. Windows／macOS 維持一致的原子不覆寫語意。
7. `.work` 尚未存在時，查詢不建立目錄。
   1. 有效寫入按需建立資料路徑。
   2. Infrastructure 以原生實體檢查確認使用中的受管理路徑型態，遇到 symlink、Windows junction／reparse point 或錯型路徑時回傳 `invalid_record` 並指出該路徑。
   3. 此邊界依賴外部程序維持路徑結構且不引入外部硬連結。
   4. Store 只使用 `.work`，不探測或處理專案外層舊資料。

### 5.3 Preview 批准

1. TASK Preview 使用既有 `approval_digest()`。
   1. SHA-256 以獨立 Domain 與 Canonical Encoding 綁定 Preview ID、完整候選及實際 Reviewed Dependencies，包含預期不存在的紀錄與相關集合。
   2. 相同 Canonical Content 得到相同摘要。
   3. 正式 Record Digest 與 Correction 候選比較各有獨立契約。
2. Feature 在 Save 產生並驗證候選、實際相依、相關集合及安全發布順序。Store 以各 Preview ID 做 Content CAS，`expected_digest: null` 表示預期不存在。
3. FsStore 持有同一把 Root Lock 檢查實體路徑、讀取並驗證現有 Envelope、比對 CAS 及重驗相依。
   1. 全部通過且內容相同時，直接回傳既有 Envelope，後續實際寫入才會清理合法遺留的 `write.tmp`。
   2. 內容不同時原子發布並回讀。
   3. FsStore 與 MemoryStore 維持相同內容、相依及衝突語意。
4. Content CAS 依當前內容判斷。同內容的併發重存可以成功，實質變更會使競爭寫入的舊摘要失效。摘要不追蹤中間寫入或刪除歷程。Host 的審查、批准與授權生命週期見 [Task 規範](../../skills/work/instructions/task/instructions.md)。
5. Store 僅接受現行內容摘要。遇到不相容的 Preview 格式，回傳完整性錯誤並保留原檔。舊版計數器路徑在現行 Store 管理範圍之外。

### 5.4 多筆計畫與恢復

1. 整體計畫須 Preflight，逐筆原子發布並維持合法依賴。
2. Infrastructure 對每筆發布與成功後清理，各自在短鎖內重新核對候選摘要、版本及相依集合後寫入或清理。
   1. 失敗時停止，保留尚未清理的 Preview 及已發布歷史。
   2. 恢復依正式狀態與精確的 Reviewed Before／Approved After，只發布尚未完成且仍相容的紀錄。
3. 允許計畫內相依異動，不允許外部相關衝突。
4. Preview 的安全儲存、替換及完成後清理均使用 CLI／CAS；不另存發布進度、Journal、持久化圖或 Cache。

### 5.5 彈性與語意邊界

1. 不因寫入或資料一致性需求，強制所有操作使用 Preview／Apply 或通用交易框架。
2. Work 不提供獨立復原指令或舊版交易 Migration。
3. 個別 TASK Acceptance 保存實際引用的 prerequisite TASK 版本；Feature 據此檢查已完成成果、歷史實質異動及相關驗收／修正證據的有效性與集合一致性。
4. 未引用該成果的結論不因其版本變動一律失效。Host 負責尚未確定的間接語意影響，不增加批准或修正 Registry。

## 6. 模組與測試

1. 每個 Crate 按用途組織目錄，依實際需求建立；不為形式新增模組或 Crate。

| 位置 | 職責 |
| --- | --- |
| `src/` | 正式程式碼及就近的單元測試。 |
| `resources/` | 執行時靜態資源。 |
| `tests/` | 整合測試及測試專用輔助程式。 |
| `Cargo.toml` | Crate 定義及依賴。 |

### 6.1 模組與測試位置

1. 模組按功能與職責組織；單檔足夠時不強制拆分。
2. 多檔模組以 `foo.rs` 搭配 `foo/` 子目錄組織，不使用 `foo/mod.rs`。
3. 單元測試置於 `foo/tests.rs`，由 `foo.rs` 以 `#[cfg(test)] mod tests;` 宣告，不內嵌 `mod tests { ... }`；Crate 根置於 `src/tests.rs`。
4. `tests/` 下每個直接的 `.rs` 檔為獨立測試目標；多檔整合測試的共用輔助程式置於 `tests/<name>/mod.rs`，避免被視為獨立測試目標。
5. 僅公開上層實際需要的 Use Case、Port 及型別，不為測試擴大公開 API。單元測試就近放置；跨 Crate 整合測試置於可合法組合受測依賴的上層，所有測試依賴遵守架構矩陣。

### 6.2 測試資料

1. 測試資料、輸入與預期結果由測試程式定義及建立，不建立獨立 Fixture 檔案或 `fixtures/` 目錄。
2. 資料留在實際使用它的測試目標內，可用 JSON 字面值、強型別建構或該測試專用輔助函式表達；優先經正式業務入口產生實際資料。
3. 需要檔案或專案樹時，由測試建立獨立暫存資料；不得將測試專用資料移入正式資源。
4. 禁止集中式 Examples Registry、供測試使用的 Production API、`test-support` Cargo Feature 或獨立 Test Support Crate。

### 6.3 可重現性與驗證範圍

1. 測試須可重現，不依賴未受控制的時間、亂數或外部環境。
2. 只驗證現行契約，不測試舊版 CLI、Schema 或資料格式的相容性；具業務、安全或邊界價值的案例依現行語意定義。
3. 不得只為使測試通過而修改預期結果。
4. 驗證架構分層、跨領域隔離、公開契約一致性、正式資料與交易完整性、單一 Root 階層、Shared 與 Skill 來源隔離、去重及增量載入。
5. 同步清除不再適用的舊架構測試與資源，不以保留空殼或降低有效驗收規則替代重構；支援平台的實際 binary 與安裝整合依 Installer 契約驗證。

### 6.4 測試責任

| Owner | 必要驗證 |
| --- | --- |
| Contract Core | 共用 Schema 驗證、型別連結、探索、根欄位投影、回應封裝及錯誤邊界。 |
| Model | 型別、Serde 形狀、Parser 與型別基本不變條件。 |
| Operations | 純規則與完整業務矩陣。 |
| Feature | Use Case／Port 互動、Store 狀態及歷史、批准／寫入邊界。 |
| Infrastructure | 真實 IO／Path／Link／Lock、交易、完整性與復原。 |
| Flow | 用例組合、脈絡及錯誤映射，不完整重測 Feature 規則。 |
| CLI | 實際 Parser／Wire／Exit、領域宣告與代表性跨層整合。 |
| Architecture Guard | 現行領域／分層依賴及型別限制，含守衛自身正反向回歸。 |

1. 精簡以相同輸入語意、實際 Assertion 及下層承接證據為準；先補缺口，再移除完整重複矩陣。上層保留自身新增風險，不以 generic 引擎正確代替實際領域宣告、Serde／handler 或真 subprocess。
2. Windows／macOS 的共通 Link 測試使用同名 Identity 與等效的檔案／目錄拒絕斷言。
   1. Windows Junction／File Symbolic Link 與 macOS file／directory symlink 必須真實建立。
   2. 能力或權限不足須明確失敗並保留診斷，不以 return／ignore／Silent Skip 通過。
3. 持續清理沒有現行價值的歷史名稱黑名單、重複 Setup、Helper、參數及斷言；無完整承接證據者保留。不得為減量門檻、固定測試數量或形式覆蓋比例改變有效驗證，不建立永久測試 Registry。
4. Workspace 的完整編譯、Discovery、Execution、Doc 及跨平台 Evidence 契約由 [Actions 驗證規範](../github/actions/validation.md) 定義；本節只定義測試責任，不重複 CI 編排。
5. 測試承接遵循 [驗證責任與測試承接](../formal-verification/architecture.md#8-驗證責任與測試承接)；本節 Owner 邊界、公開 Parser／Serde／Schema、資料歷史及原生 IO 各有獨立保護責任。
6. 維護者新增或變更 CLI 測試前，核對受影響契約、Owner、既有案例及其實際 Assertion，優先補強適用的既有案例。
   1. 只有新增錯誤偵測責任才增加獨立測試或跨層執行。
   2. 依實際差異驗證行為及 Bug Fix，補足缺口或指出可承接的具名案例與斷言。
   3. 回歸案例須能偵測原始缺陷。
   4. 純重構核對既有覆蓋，並保留原生與整合層的獨有保護。
   5. 此責任適用於本專案維護，與 Work 啟用無關。

## 7. 形式化規格維護

1. Work／Skill／Contract 外部業務契約變更時，依 [Lean 架構](../formal-verification/architecture.md) 同步核對模型、必要性質及現行來源。純實作重構不強制改 Lean；原有 Rust 測試及跨平台證據仍須保留。Lean 不參與 Cargo 建置或 Runtime，也不產生 Rust。
