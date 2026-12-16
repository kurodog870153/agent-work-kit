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

1. 公開安裝位置參數為 `--base-dir`，預設使用 macOS `HOME` 或 Windows `USERPROFILE`，亦可明確指定或在互動模式選擇自訂基底。Codex 固定使用 `base_dir/.agents/agent-work-kit`，Claude Code 固定使用 `base_dir/.claude/agent-work-kit`。兩平台各自集中推導，供安裝、State 身分驗證與交易復原重用。拒絕舊 `--install-dir` 及 `--skills-dir`。
2. `base_dir` 是正規化的絕對基底路徑。`install_dir` 是依 Host 推導的單一管理根目錄：`skills/{work,tooling,shared}`、`bin/{work,skill}`、`install-state.json`。Skill CLI 的 `--install` 應指向受管理的 `skills_dir`（`install_dir/skills`）。Release ZIP 根目錄的 README 不安裝到此根目錄。
3. `host_skills_dir` 由 `base_dir` 與 Host 推導，Codex 使用 `base_dir/.agents/skills`，Claude Code 使用 `base_dir/.claude/skills`；只建立實體 `work/SKILL.md`、`tooling/SKILL.md` 及必要目錄，不為 Shared 建立入口。Repository 與 ZIP 保留原模板，`install_dir/skills` 不保留 `SKILL.md` 副本。Windows／macOS 不建立、解析或沿用受管理資源的連結。
4. Host Skills 目錄中的第三方 Skill（包括外部連結）不屬於本套件來源、Manifest 或交易範圍；Installer 僅管理經驗證的 Work／Tooling 探索入口。不得放寬 `install_dir/skills` 內各來源與非法連結的拒絕規則。
5. 首次安裝只接受未占用的安全入口；重新安裝驗證現行 State、Manifest 與入口後更新實體檔案。缺失、修改、不明內容、舊版安裝／交易或非法連結均安全拒絕並保留原內容，不自行修復或遷移。Installer 不修改 Host 原生探索設定，不將模擬驗收宣稱為真實 Host 實測。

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

### 2.2 互動式結束

1. Windows／macOS 的 Source、Package、Downloader 互動式安裝在成功、失敗、取消及 Dry Run 結束時，均保留最終訊息並等待使用者確認；非互動、無可用互動輸入及 CI 不暫停。
2. 僅最外層入口負責暫停一次；Downloader 委派 Package 不改變其互動選擇。暫停之前完成交易處理、安全清理及解鎖；保留原始訊息及 Exit Code，不增加公開參數。

## 3. 安裝核心

安裝核心統籌安裝交易與邏輯職責的協作，不重複各職責的內部邏輯。

| 邏輯職責 | 責任 |
| --- | --- |
| CLI 與設定 | 依共用選項契約解析引數、決定 Host 與安裝位置，取得必要的安裝選擇及確認。 |
| 目標預檢 | 驗證環境、版本、既有狀態與實際內容、目標安全性及正在使用的 binary；保留未知或不安全內容並拒絕接管。 |
| 安裝資源 | 準備並驗證完整的 Work／Tooling Skill、Shared、Work／Skill CLI 及已啟用的 Global Instructions 資源，處理 Host 差異、Shared 與 CLI 入口及各元件自身的安裝操作與結果驗證。 |
| 交易管理 | 統籌使用者層級互斥、交易生命週期、整體提交及失敗處理。 |
| 狀態管理 | 統一驗證、管理正式安裝狀態及必要的交易暫存資訊。 |

### 3.1 回覆語言

1. Source、Package 與 Downloader 共用 `--response-language <language>`。Installer 是同組有效安裝語言偏好的唯一寫入者。
2. 明確指定的值優先。省略時，首次安裝預設為 `auto`，重裝沿用同組有效安裝的偏好。互動模式可修改偏好，留空即可接受預設。
3. 語言值須為合法 Unicode，去除外側空白後以 UTF-8 計 1 至 256 Bytes。`auto` 接受 ASCII 大小寫變體，正式值一律使用小寫。非法編碼、控制字元、Unicode 行段分隔字元及明確指定的空白值均須拒絕。

### 3.2 Global Instructions

1. 未啟用時，略過 Global Instructions 的目標檢查與交易。啟用時，取代既有內容須符合使用者授權。
2. 已啟用的 Global Instructions 須使用同組有效安裝的語言偏好。發布套件與已安裝文件須分別通過完整性驗證，交易完成時受管理文件須與 State 一致。
3. 停用、拒絕取代或改位置時保留舊文件，並在已知留存情境提示。

### 3.3 目標保護

1. 預覽安裝不得修改正式安裝目標。不得刪除或覆蓋無法確認歸屬或與本次安裝無關的資料。
2. Shared 由本套件管理。所有權須有充分證據，同名目錄不足以確認歸屬。來源或目標含未知內容、來源邊界不明或與其他 Skill／套件衝突時，依安全預檢拒絕不安全的接管。

## 4. 安裝交易

1. 每次安裝是一個整體交易，Work／Tooling Skill、Shared、Work／Skill CLI 與每次安裝的 Work／Tooling 實體 Host 入口必須共同安裝；Global Instructions 啟用時納入同一交易。各元件只是交易參與者，不得獨立安裝或提交。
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

安裝根目錄與 Global Instructions 目標可能分屬不同磁碟；交易與復原不得依賴跨磁碟原子移動。目標不可寫入或含非法連結時安全拒絕，不自行提權、跟隨連結或修改系統安全設定。正式寫入前失敗須保留原有安裝；正式寫入後失敗或中斷，由整體交易統一處理並保留必要的復原資訊。未完成的交易不得宣告成功；無法安全處理時保留現況並回報原因。須具備安全復原能力，不強制 Rollback、Resume 或獨立復原機制。

## 5. 安裝狀態

1. 每組安裝的正式狀態僅有一個權威來源，對應 Runtime CLI、Shared、Skill 的同一組有效安裝及 Host。所有正式狀態及必要暫存資訊由整體交易集中管理，各元件不得獨立管理或提交安裝狀態。
2. Source、Package 與各平台遵循共用狀態契約。唯一狀態檔位於 `install_dir/install-state.json`，僅以 `base_dir` 記錄絕對基底路徑，由 `host` 推導 `install_dir`，並核對正式安裝目標。交易暫存 State 同樣核對正式目標；保留 Host、整體發布版本、Rust workspace 版本、Global Instructions、完成狀態及受管理檔案 Manifest，不增加 `host_skills_dir` 或連結專用欄位。`files` Manifest 新增 `host-skills/work/SKILL.md` 與 `host-skills/tooling/SKILL.md` 邏輯路徑及渲染後實際 SHA-256，由 Host 與 `base_dir` 推導實體入口。正式 State 使用八欄位，不另存探索目錄；`files` 為非空物件陣列，每筆僅包含 `path`（唯一合法邏輯相對路徑）及 `sha256`（64 字元小寫十六進位字串）。固定以 Pretty JSON 寫入：UTF-8 without BOM、兩個空格縮排、LF、檔尾換行，根欄位依 host／version／rust_workspace_version／base_dir／global_instructions_dir／response_language／status／files 順序、檔案欄位依 path／sha256 順序、files 依 path ordinal 升冪。讀取依 JSON 語意驗證，不限制空白、欄位或陣列順序；拒絕未知、缺少或重複欄位及不合法型別、內容。缺少 `response_language` 的舊版 State、舊版交易格式及舊版字串陣列 Manifest 不視為有效，不提供遷移。不要求內部集合型別一致或新增執行依賴。
3. 發布版本以根目錄的 [`VERSION`](../../VERSION) 為準。[Rust workspace](../../cli/Cargo.toml) 版本以其 Cargo manifest 的 workspace 版本為準，兩者不得混用。安裝狀態、發布套件與 Work／Skill CLI 的 Rust host 中繼資料須使用一致的 Rust workspace 版本語意。
4. 暫存資訊僅供交易判斷及必要復原使用，不是正式安裝狀態；完成後清理不再需要的交易資訊。狀態檔存在不代表安裝有效，須同時驗證實際安裝內容。
5. 重新安裝時僅沿用同一 Host 的有效既有設定，明確的使用者選擇優先。目標目錄不存在或為空且無既有安裝時視為首次安裝，預設啟用 Global Instructions；目標已有內容但無有效狀態時，保留原內容並拒絕接管，但已確認屬於未完成交易的內容可依交易失敗處理原則安全處理。

## 6. 安裝驗證

1. Source 與 Package 須依相同資源契約安裝；驗證各支援平台及 Host 的 Work／Tooling Skill、Shared、Work／Skill CLI、契約查詢入口、安裝狀態及實際 Shared／CLI 解析的一致性。Shared 必須有唯一共用 Bootstrap，僅安裝實際存在的 Modules，且不被當成獨立 Skill；驗證兩個 Skill 均可從同一組有效安裝獨立解析、使用 Shared 及所需 CLI，拒絕混用其他安裝或無效資源，不依賴另一 Skill 或 Global Instructions 啟用。
2. 安裝器只支援現行安裝契約的首次安裝、重新安裝與失敗復原，不解析舊版安裝狀態，不提供升級、遷移或專用清理；沒有有效現行狀態的既有內容依第 5 節保留並拒絕接管。
3. 保留套件及下載資源的完整性驗證（含既有外部 SHA-256）、使用者層級互斥、邏輯原子性、狀態提交及安全復原。Skill／Work 不強制 Fingerprint 的設計不適用於此套件完整性契約。
4. 安裝鎖驗收限於同一使用者並行拒絕、正常退出後再次取得、異常退出後再次取得，以及實際 SID／UID 的輕量識別檢查；不新增跨使用者完整並行安裝 E2E、共用目標鎖或帳號隔離測試。保留既有安裝交易、路徑安全、跨磁碟安裝及復原驗收。
5. 一般 CI 驗證三入口、雙 Host、安裝鎖、交易復原、自訂／跨本機磁碟、含空白及合法非 ASCII 路徑、安全邊界及既有 Release E2E 網路隔離。模擬 Host 從非安裝 CWD 實際使用生成入口的路徑讀取 Bootstrap、Root、State 並執行 CLI；不要求真實 Host 或非管理員專項驗收。

### 6.1 驗證責任

| 層級 | 責任 |
| --- | --- |
| Native Module | Parser／Policy／Lock／Integrity 的完整原生正反規則。 |
| Native Core | 安全預檢、State、各必要交易階段、首次／更新失敗、Crash／Recovery 的實際 Bytes 與清理。 |
| Entry | 三入口的 argv、Help／Dry Run／Verbose、Exit、互動／取消及下層委派。 |
| Package／Downloader E2E | 真實 ZIP／Checksum／傳輸、各 Host 實際安裝、代表性 rollback/crash、共存與 Network Isolation。 |
| Installed Host Smoke | 部署後入口及 Runtime 使用，責任遵循 Skill 架構；Binary 身分遵循 Actions 規範。 |

1. Host-independent 完整規則歸屬 Native Module／Core，不因入口或 Host 重跑；各 Host 仍必須驗證其實體入口、資源、Global Instructions、安全與獨立啟用。精簡上層之前先補足下層相同語意及原因／Exit Assertion。
2. Transaction 驗證保留所有必要 Failure／Crash 階段，包含 commit failure；恢復須比對原有／新內容與 State 的確切 Snapshot，不能只驗程序成功或 Transaction 目錄消失。Windows/macOS 依相同語意命名，技術 Helper 可不同。
3. 跨 Volume／Drive 必須以真實不同檔案系統驗證自訂基底內的 Host Entry、Home Skill 入口未建立、跨磁碟 Global Instructions Backup／新 Source Bytes、Recovery 及 Temporary 清理。僅當 Runner 沒有獨立 Home Volume／Drive（實際裝置／磁碟根判斷）時，允許明確 `[SKIP] Cross-volume recovery: No separate Home volume available.`；不建立或掛載額外磁碟、不使用 Mock、不宣告該案例通過。實際具備環境時必須執行完整驗證；其他失敗、未明示的跳過、探測或建立測試目錄錯誤均不得視為成功。Windows/macOS 採相同語意；此例外不適用 Rust Workspace／Doc Tests 或其他必要 Native 測試。
4. Source Installer 的原生 Build 與正式 CI 封裝輸入必須隔離；Source／Package 每個 Root 的完整 Skill Validate 一次，各 Skill 仍各自 Discover／Resolve。不用 Mock 取代原生 Lock、Process Tree／Job Object、Console、Firewall／Sandbox 或實際 ZIP 交付。
5. 更新失敗及中斷復原可沿用符合案例前置條件的已驗證安裝。空白首次安裝、未知內容及需要不同設定的案例保留獨立環境。依 HostLayout 建立 Snapshot，核對復原及共存操作是否保留各自的 State、受管理資源、實體探索入口及 Global Instructions。
6. Host 模擬依實際 State 的基底與 Host 核對探索目錄身分及實體目錄安全，並驗證指向另一安裝的實體入口遭拒。Package Runner 的產物準備與重用見 [GitHub Actions 驗證規範](../github/actions/validation.md)。
7. 本節各層的承接關係遵循 [驗證責任與測試承接](../formal-verification/architecture.md#8-驗證責任與測試承接)。復原有效性由交易提交狀態及實際內容共同界定；實體樹、ZIP 成員與外層 Checksum 分別具有完整性驗證責任。

## 7. 形式化規格與封裝隔離

安裝身分、所有權、交易及復原契約變更依 [Lean 架構](../formal-verification/architecture.md) 核對模型與證明，原生 IO、Lock、實際 Bytes、安全邊界及跨磁碟驗證仍依第 6 節保留。Source／Package／Downloader 不依賴 Lean；正式封裝資源集合排除 Proof、`.lake/`、工具鏈及維護規範，不得因 Repository checkout 而整樹納入。
