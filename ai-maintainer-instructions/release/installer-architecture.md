---
name: Release 安裝器架構規範
description: 維護安裝入口、封裝邊界、核心職責、交易或安裝狀態時適用；單純撰寫 Release 摘要或使用者操作說明時不適用。
metadata:
  tags:
    - installer
    - release-package
---

# Release 安裝器架構規範

## 1. 架構定位

本文件定義安裝器的目標架構、職責、邊界、資料流及必要約束，供維護安裝器時遵循，不描述目前實作的完成程度，不限制實體模組結構、程式語言或儲存方式。使用者操作見 [Release 安裝指引](../../docs/release/README.md)。

## 2. 安裝入口與封裝

1. 各支援平台遵循相同的安裝選項、狀態及行為契約；Host 專屬的安裝位置、指令及設定由 Host 差異處理，不混用不同 Host 的安裝內容與狀態。
2. Release 負責發布版本管理、binary 建置、套件封裝、資產驗證及發布；每個發布套件獨立對應單一版本、Host 與平台。Installer 負責取得、驗證及安裝資源，不負責發布或封裝 Release 資產。
3. Release 與 Installer 透過共用套件契約銜接；套件提供完整安裝資源、版本、Host、平台及必要完整性資訊，雙方不依賴彼此內部實作。
4. 安裝資源分為 Runtime Skill（Work、Tooling 的領域 Markdown 指令）、Shared 共用指令資源（`skills/shared/bootstrap.md` 及實際存在的 `bootstrap/` Modules）、共用 Runtime CLI（Work CLI、Skill CLI）及選用 Global Instructions。Shared 不屬於獨立 Skill，不含 `SKILL.md`；兩個 Skill 使用同一組安裝的 Shared，不各自封裝或安裝副本。CLI 與 Skill 分離，不在各 Skill 內安裝專屬 binary，不再封裝或安裝 Tooling Binary、Contract Skill。Installer 由套件內的既有 `SKILL.md` 模板生成 Host 實體入口並注入同組 Shared、Root、必要 CLI、Skill CLI `--install` 與 State 的絕對路徑；Host 直接使用該入口，不要求固定實體目錄或 PATH 配置，也不得任意混用其他安裝的版本、資源或 Host。

| 入口 | 職責 |
| --- | --- |
| Source | 從同一原始碼樹取得版本、Skill、Shared、Global Instructions 並建置所需 binary，不依賴已發布套件。 |
| Package | 使用套件中的預編譯 binary 和其他資源，驗證套件完整性、版本、Host、平台及 binary 後交給安裝核心。 |
| Downloader | 從入口所屬的固定 Release tag 取得所選 Host 與平台的套件，驗證外部 SHA-256 及下載內容後委派 Package；原樣保留安裝選項的引數順序與邊界，不重複實作安裝邏輯。 |

Source 與 Package 共用該平台的安裝核心，遵循相同的安裝交易與狀態契約。

### 2.1 安裝根目錄與 Host 探索邊界

安裝基底 `base_dir` 是正規化的絕對路徑。使用者可用 `--base-dir` 指定，或在互動模式選擇。預設基底為 macOS 的 `HOME` 或 Windows 的 `USERPROFILE`。Codex 的 Host 目錄是 `base_dir/.agents`，Claude Code 則是 `base_dir/.claude`。安裝、State 身分驗證和交易復原共用這套路徑推導規則。舊參數 `--install-dir` 與 `--skills-dir` 均拒絕。

每次安裝完整部署所選 Host 下的三個專屬目錄。重新安裝也會取代這三個目錄中的額外檔案和自訂內容。

| 相對於 Host 目錄 | 內容 |
| --- | --- |
| `agent-work-kit/` | 安裝根目錄（`install_dir`），內含 `skills/{work,tooling,shared}`、`bin/{work,skill}` 及 `install-state.json`。 |
| `skills/work/` | 由安裝器生成的 Work 入口 `SKILL.md`。 |
| `skills/tooling/` | 由安裝器生成的 Tooling 入口 `SKILL.md`。 |

1. 其他 Host、第三方 Skill、父目錄及範圍外的使用者資料須保留。第三方 Skill 的連結也在管理範圍之外。安裝器保留 Host 原生探索設定。
2. Skill CLI 的 `--install` 指向 `install_dir/skills`。Repository 與 ZIP 保留入口模板，實體入口只寫入對應的 Host 探索目錄。Shared 不建立探索入口。ZIP 中的 README 不部署至安裝根目錄。
3. 既有檔案有異動、缺漏或多出內容，或 State 缺失、無效、屬於其他安裝，皆可重新部署。安裝前仍須依第 3.3 節驗證目標安全。

```mermaid
flowchart TD
    Release[Release] --> Assets[發布套件與完整性資訊]
    Assets --> Downloader[Downloader]
    Assets --> Package[Package]
    Downloader --> Package
    Source[Source] --> Core[Installer Core]
    Package --> Core
    Core --> Transaction[整體安裝交易]
    Transaction --> State[正式安裝狀態]
```

### 2.2 Downloader 進度與互動式結束

1. Downloader 在可互動且輸出未重新導向的終端預設顯示 ZIP 傳輸進度。可取得可靠總大小時，百分比依實際接收量計算。大小未知時顯示傳輸活動。CI、非互動和重新導向的輸出使用固定階段訊息。
2. Windows／macOS 的 Source、Package、Downloader 互動式安裝在成功、失敗、取消及 Dry Run 結束時，均保留最終訊息並等待使用者確認；非互動、無可用互動輸入及 CI 不暫停。
3. 僅最外層入口負責暫停一次；Downloader 委派 Package 不改變其互動選擇。暫停之前完成交易處理、安全清理及解鎖；保留原始訊息及 Exit Code，不增加公開參數。

## 3. 安裝核心

安裝核心統籌安裝交易與邏輯職責的協作，不重複各職責的內部邏輯。

| 邏輯職責 | 責任 |
| --- | --- |
| CLI 與設定 | 依共用選項契約解析引數、決定 Host 與安裝位置，取得必要的安裝選擇及確認。 |
| 目標預檢 | 驗證環境、版本、目標的實體路徑與權限，檢查既有 binary 是否正在使用。 |
| 安裝資源 | 準備並驗證完整的 Work／Tooling Skill、Shared、Work／Skill CLI 及已啟用的 Global Instructions 資源，處理 Host 差異、Shared 與 CLI 入口及各元件自身的安裝操作與結果驗證。 |
| 交易管理 | 統籌使用者層級互斥、交易生命週期、整體提交及失敗處理。 |
| 狀態管理 | 統一驗證、管理正式安裝狀態及必要的交易暫存資訊。 |

### 3.1 回覆語言

1. Source、Package 與 Downloader 共用 `--response-language <language>`。Installer 是同組有效安裝語言偏好的唯一寫入者。
2. 明確指定的合法值優先。省略時沿用同組 State 的語言偏好，取不到合法設定時使用 `auto`。互動模式先決定是否納入 Global Instructions，啟用且未明確指定語言時才詢問語言，留空接受顯示的預設值。
3. 語言值須為合法 Unicode，去除外側空白後以 UTF-8 計 1 至 256 Bytes。`auto` 接受 ASCII 大小寫變體，正式值一律使用小寫。非法編碼、控制字元、Unicode 行段分隔字元及明確指定的空白值均須拒絕。

### 3.2 Global Instructions

1. 未啟用時，略過 Global Instructions 的目標檢查與交易。啟用時，取代既有內容須符合使用者授權。
2. 已啟用的 Global Instructions 須使用同組有效安裝的語言偏好。發布套件與已安裝文件須分別通過完整性驗證，交易完成時受管理文件須與 State 一致。
3. 停用或改位置時保留舊文件，並在已知留存情境提示。目標內容有差異且未獲取代授權時，保留該文件、提示使用者並繼續安裝其餘資源。正式 State 與 Manifest 僅記錄本次納入管理的 Global Instructions。

### 3.3 目標保護

1. 受管理目錄須為實體目錄，或位於安全且可建立的路徑。遇到符號連結、junction、reparse point、特殊檔案、路徑型態不符、權限不足或 binary 正在使用時，依實際原因拒絕。安裝來源、工作目錄、交易目錄及選用的 Global Instructions 必須避開會被取代的範圍。安裝器不得跟隨非法連結、自行提權或修改系統安全設定。
2. 互動安裝選定 Host 和基底後，先處理可安全復原的上次交易，再讀取設定。顯示三個完整路徑及取代警示，收集 Global Instructions 的獨立授權，最後統一確認一次。取消會停止本次安裝。非互動模式依參數與預設設定執行。
3. Dry Run 只預覽，遇到待復原交易時回報並退出。它不得執行復原或修改正式安裝資源。

## 4. 安裝交易

1. 三個專屬目錄與本次納入管理的 Global Instructions 共同提交。三個目錄分階段取代，新 State 在正式資源驗證通過後最後發布。
2. 安裝器定位為個人使用者安裝工具。僅以作業系統實際使用者身分（Windows SID、macOS UID）取得單一原生安裝鎖；同一使用者跨 Host、安裝目標及登入 Session 互斥，不同使用者使用各自獨立的安裝資源時可並行。鎖定涵蓋可變狀態預檢、復原、交易與清理；取得失敗安全拒絕，正常或異常退出後依原生鎖生命週期釋放。不支援不同使用者共用同一實體安裝根目錄、Host 探索目錄或 Global Instructions 目標，不提供跨使用者目標鎖或產品級帳號隔離；資源存取權限由作業系統管理。
3. 採用邏輯原子性，允許分階段寫入，但未提交的中間狀態不得視為有效安裝或供相依工作使用。所有必要資源及正式安裝結果通過驗證後，才能統一提交。

| 邏輯階段 | 職責 |
| --- | --- |
| Preflight | 確認環境、既有狀態、安裝目標及必要授權，不修改正式安裝內容。 |
| Prepare | 準備並驗證所有參與者的安裝資源及必要的交易資訊，不修改正式安裝內容。 |
| Apply | 將已驗證的資源寫入正式安裝目標。 |
| Verify | 驗證所有參與者的實際安裝結果及整體一致性。 |
| Commit | 統一提交正式安裝狀態，確認提交成功後才視為安裝完成。 |

以上為邏輯階段，可依實作需要組織，但不得破壞其職責、必要相依順序及約束。

### 4.1 中斷與復原

1. 新交易資料放在 Host 目錄的 `.agent-work-kit-txn/`，與 `agent-work-kit/` 同層。安裝前也要檢查舊位置 `agent-work-kit/.agent-work-kit-txn/`。僅支援同層位置的現行格式交易復原。偵測到舊位置的任何交易資料（含兩處同時存在）即拒絕並保留原始資料，不讀取舊 Plan、不復原或遷移。現行位置交易若身分不符、格式不明或無法確認安全，也保留現況並回報原因。
2. 寫入前保存各參與者的原始狀態，包括目標是否存在、空目錄及原始 State 內容。原始 State 可以無效或缺失。提交決定前失敗或中斷，復原該次交易的原始狀態。提交決定後中斷，驗證已部署資源並完成 State 發布與清理。復原後的舊安裝仍須獨立通過有效性檢查。
3. Global Instructions 可能與安裝根目錄分屬不同磁碟。跨磁碟的檔案須在目標磁碟上完成安全發布，並保有可驗證的備份。交易或復原無法安全完成時，保留所需資料並回報原因。交易資料清除後，才可依第 5 節判定安裝有效。

## 5. 安裝狀態

1. 每組安裝的正式狀態僅有一個權威來源，對應 Runtime CLI、Shared、Skill 的同一組有效安裝及 Host。所有正式狀態及必要暫存資訊由整體交易集中管理，各元件不得獨立管理或提交安裝狀態。
2. 正式 State 位於 `install_dir/install-state.json`。八個欄位依序為 `host`、`version`、`rust_workspace_version`、`base_dir`、`global_instructions_dir`、`response_language`、`status`、`files`。讀取正式或暫存 State 時，由 `base_dir` 與 `host` 推導路徑，核對同一組安裝的實際目標。
   1. `files` 是非空 Manifest，每筆只有唯一合法的邏輯相對路徑 `path` 和由 64 個小寫十六進位字元組成的 `sha256`。兩個 Host 入口記為 `host-skills/work/SKILL.md` 與 `host-skills/tooling/SKILL.md`，記錄生成後的實際 SHA-256。實體入口路徑由 Host 和基底推導。
   2. 寫入使用無 BOM 的 UTF-8、兩個空格縮排、LF 和檔尾換行。Manifest 依 `path` 的 ordinal 順序排序，每筆先寫 `path` 再寫 `sha256`。
   3. 讀取依 JSON 語意驗證，允許不同的空白、欄位及陣列順序。拒絕未知、缺少或重複的欄位、不合法的型別或值，以及缺少 `response_language` 或使用字串陣列 Manifest 的舊 State。各平台共用此契約，內部資料結構由各平台決定。
3. 發布版本以根目錄的 [`VERSION`](../../VERSION) 為準。[Rust workspace](../../cli/Cargo.toml) 版本以其 Cargo manifest 的 workspace 版本為準，兩者不得混用。安裝狀態、發布套件與 Work／Skill CLI 的 Rust host 中繼資料須使用一致的 Rust workspace 版本語意。
4. 暫存資訊供交易判斷及必要復原使用，完成後清理。由生成入口的 State 路徑辨識安裝根目錄，查核根目錄同層與根目錄內的 `.agent-work-kit-txn`。安裝須通過正式 State 與實際內容驗證，且兩個位置均無待處理交易，才可供 Runtime 使用。
5. 設定優先順序為明確指定的合法值、同 Host 且同基底的合法 State、安裝器預設。沿用 State 設定時，只驗證 State 格式及安裝身分。舊資源與 Manifest 有差異，仍可沿用設定。沒有可沿用的設定時，預設語言為 `auto`，Global Instructions 預設啟用。

## 6. 安裝驗證

1. Source 與 Package 須依相同資源契約安裝；驗證各支援平台及 Host 的 Work／Tooling Skill、Shared、Work／Skill CLI、契約查詢入口、安裝狀態及實際 Shared／CLI 解析的一致性。Shared 必須有唯一共用 Bootstrap，僅安裝實際存在的 Modules，且不被當成獨立 Skill；驗證兩個 Skill 均可從同一組有效安裝獨立解析、使用 Shared 及所需 CLI，拒絕混用其他安裝或無效資源，不依賴另一 Skill 或 Global Instructions 啟用。
2. 驗證首次安裝、重新安裝與失敗復原。重新安裝依第 2.1 節重新部署三個目錄。舊版 State 不提供設定或安裝有效性證據，舊位置交易依第 4.1 節處理。安裝器不提供資料遷移或專用清理。
3. 保留套件及下載資源的完整性驗證（含既有外部 SHA-256）、使用者層級互斥、邏輯原子性、狀態提交及安全復原。Skill／Work 不強制 Fingerprint 的設計不適用於此套件完整性契約。
4. 安裝鎖驗收限於同一使用者並行拒絕、正常退出後再次取得、異常退出後再次取得，以及實際 SID／UID 的輕量識別檢查；不新增跨使用者完整並行安裝 E2E、共用目標鎖或帳號隔離測試。保留既有安裝交易、路徑安全、跨磁碟安裝及復原驗收。
5. 一般 CI 驗證三入口、雙 Host、安裝鎖、交易復原、自訂／跨本機磁碟、含空白及合法非 ASCII 路徑、安全邊界及既有 Release E2E 網路隔離。模擬 Host 從非安裝 CWD 實際使用生成入口的路徑讀取 Bootstrap、Root、State 並執行 CLI；不要求真實 Host 或非管理員專項驗收。

### 6.1 驗證責任

| 層級 | 責任 |
| --- | --- |
| Native Module | Parser／Policy／State Reader／Lock／Integrity 及適用原生 Process／Console Helper 的完整正反規則，不為單一模組規則啟動完整安裝。 |
| Native Core | 每平台共用核心的安全預檢、State、設定繼承、Global、互動、完整目錄取代、各必要交易階段、首次／更新失敗、Crash／Recovery 的實際 Bytes 與清理。 |
| Entry | 三入口的實際 argv（含合法特殊字元）、Help／Dry Run／Verbose、Exit、互動／取消及下層委派；Windows Batch／PowerShell 5.1 的獨有引數、Exit 及失敗診斷。Downloader 以原生終端和可控的本機 HTTP 傳輸驗證下載中的真實進度、未知大小、固定階段訊息與中斷；Help 不下載。 |
| Source／Package／Downloader E2E | 真實 Source 原生 Build、ZIP／Checksum／傳輸、各 Host 實際安裝、代表性 rollback/crash、共存與 Network Isolation；不重跑下層完整規則。 |
| Installed Host Smoke | 部署後入口及 Runtime 使用，責任遵循 Skill 架構；Binary 身分遵循 Actions 規範。 |

1. Host-independent 完整規則歸屬 Native Module／Core，每平台完整驗證一次，不因入口或 Host 重跑。各 Host 仍必須驗證其身分、實體入口、資源、實際 Global Instructions 生成、自訂基底、第三方與另一安裝隔離、安全及獨立啟用；Host 特有分支、路徑或資源不得以另一 Host 結果代替。共通設定、State、Global、語言、互動及交易變體不在每個 Host 重跑。精簡上層之前先補足下層相同語意及原因／Exit Assertion。
2. Native Core 保留所有必要 Failure／Crash 階段，包含 commit failure、State publish／cleanup、原始 State 缺失／無效、外部 Global 與不可安全復原的保護；恢復須比對原有／新內容與 State 的確切 Snapshot，不能只驗程序成功或 Transaction 目錄消失。E2E 在每平台對具有獨立整合風險的入口保留代表性 rollback/crash，不按 Host 複製完整交易矩陣。Windows/macOS 依相同語意命名，技術 Helper 可不同。
3. 跨 Volume／Drive 必須以真實不同檔案系統驗證自訂基底內的 Host Entry、Home Skill 入口未建立、跨磁碟 Global Instructions Backup／新 Source Bytes、Recovery 及 Temporary 清理。僅當 Runner 沒有獨立 Home Volume／Drive（實際裝置／磁碟根判斷）時，允許明確 `[SKIP] Cross-volume recovery: No separate Home volume available.`；不建立或掛載額外磁碟、不使用 Mock、不宣告該案例通過。實際具備環境時必須執行完整驗證；其他失敗、未明示的跳過、探測或建立測試目錄錯誤均不得視為成功。Windows/macOS 採相同語意；此例外不適用 Rust Workspace／Doc Tests 或其他必要 Native 測試。
4. Source Installer 的原生 Build 與正式 CI 封裝輸入必須隔離；Source／Package 每個 Root 的完整 Skill Validate 一次，各 Skill 仍各自 Discover／Resolve。不用 Mock 取代原生 Lock、Process Tree／Job Object、Console、Firewall／Sandbox 或實際 ZIP 交付。
5. 更新失敗及中斷復原可沿用符合案例前置條件的已驗證安裝；共用正式 ZIP 解壓輸入、已驗證 Binary、未變更的資料及正常 Cargo 編譯輸出，不重複建立相同 Fixture 或啟動不必要的 Installer。空白首次安裝、未知內容及需要不同設定的案例保留獨立環境。Source 仍須真實離線 Build，不以 mock build 或覆寫正式 Producer 節省時間。依 HostLayout 建立 Snapshot，核對復原及共存操作是否保留各自的 State、受管理資源、實體探索入口及 Global Instructions。
6. Host 模擬依實際 State 的基底與 Host 核對探索目錄身分及實體目錄安全，並驗證指向另一安裝的實體入口遭拒。Package Runner 的產物準備與重用見 [GitHub Actions 驗證規範](../github/actions/validation.md)。
7. 本節各層的承接關係遵循 [驗證責任與測試承接](../formal-verification/architecture.md#8-驗證責任與測試承接)。復原有效性由交易提交狀態及實際內容共同界定；實體樹、ZIP 成員、外層 Checksum 及 Installed Binary 身分分別具有完整性驗證責任。重用結果須證明受驗來源及內容未變，不跨越可變更資料的操作。
8. Entry 驗證各入口獨有行為及真實委派；完整 Parser 參數變體由 Native Module 負責。Native Downloader 的傳輸、進度及 Console 變體不在實際 ZIP E2E 重做；每平台保留代表性真實 public interruption/recovery，兩 Host 各自驗證正式 ZIP 下載及安裝。Windows 獨立 Batch 測試只在 argv、Unicode、Exit、診斷與正式 ZIP 安裝均具等效實證後整併。

### 6.2 安裝測試維護

1. 新增或變更 Installer 測試前，核對現行契約、實作、現有具名案例與 Helper／參數展開；優先補強適用層級的既有案例。只有獨有錯誤偵測責任才新增昂貴程序或擴大平台／Host／入口組合。承接前確認實際 Assertion、正反資料、錯誤原因／Exit、狀態、副作用、隔離及失敗定位。
2. 僅驗證現行支援的安裝契約，不為不支援的歷史 CLI、State／Manifest、Transaction 格式、資源或工具名稱建立相容、遷移、復原或永久歷史黑名單測試。無效 State、未知／缺少欄位、非本工具所有資料、非法連結、越界、未授權覆寫及不明交易保留等現行保護採通用語意；舊交易位置安全拒絕屬避免誤刪的現行規則，不等同舊版復原。
3. 退役資源以現行精確預期集合、專屬目錄管理範圍、封裝白名單及未知參數／欄位契約承接，先補缺少的有效保護再移除逐一歷史名稱斷言。取消支援時一併清理失效實作、定理、測試、Fixture、Helper、Scenario、命名及引用，保留正式歷史 Metadata 與 Actions 證據。無等效承接的必要安全測試不得刪除。
4. 變更測試矩陣後依 [Actions 驗證規範](../github/actions/validation.md) 驗收正式執行與證據。臨時成本比較與具名承接留在 task.md，不新增永久清冊或效能 Gate。

## 7. 形式化規格與封裝隔離

安裝身分、所有權、交易及復原契約變更依 [Lean 架構](../formal-verification/architecture.md) 核對模型與證明，原生 IO、Lock、實際 Bytes、安全邊界及跨磁碟驗證仍依第 6 節保留。Source／Package／Downloader 不依賴 Lean；正式封裝資源集合排除 Proof、`.lake/`、工具鏈及維護規範，不得因 Repository checkout 而整樹納入。
