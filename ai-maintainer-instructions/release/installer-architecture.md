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

1. 本文件定義安裝器的目標架構、職責、邊界、資料流及必要約束，供維護安裝器時遵循，不描述目前實作的完成程度，不限制實體模組結構、程式語言或儲存方式。使用者操作見 [Release 安裝指引](../../docs/release/README.md)。

## 2. 安裝入口與封裝

1. 各支援平台遵循相同的安裝選項、狀態及行為契約；Host 專屬的安裝位置、指令及設定由 Host 差異處理，不混用不同 Host 的安裝內容與狀態。
2. Release 負責發布版本管理、binary 建置、套件封裝、資產驗證及發布；每個發布套件獨立對應單一版本、Host 與平台。Installer 負責取得、驗證及安裝資源，不負責發布或封裝 Release 資產。
3. Release 與 Installer 透過共用套件契約銜接。
   1. 套件提供完整安裝資源、版本、Host、平台及必要完整性資訊，雙方不依賴彼此內部實作。
   2. 共用 Staging、ZIP 壓縮與 Native Lock 受測資源的準備由 [Actions 驗證規範 §2](../github/actions/validation.md#2-開發與驗收) 定義。
   3. 各正式 ZIP 必須獨立可用，維持原生 Consumer 的成員安全、內外層 Checksum、版本及身分驗證。
   4. Source、Package、Downloader 維持原生工具，不因 CI 方法共用新增 Python 或其他 Runtime 依賴。
4. 安裝資源分為 Runtime Skill（Work、Tooling 的領域 Markdown 指令）、Shared 共用指令資源（`skills/shared/bootstrap.md` 及實際存在的 `bootstrap/` Modules）、共用 Runtime CLI（Work CLI、Skill CLI）及選用 Global Instructions。
   1. Shared 不屬於獨立 Skill，不含 `SKILL.md`。
   2. 兩個 Skill 使用同一組安裝的 Shared，不各自封裝或安裝副本。
   3. CLI 與 Skill 分離，不在各 Skill 內安裝專屬 binary，不再封裝或安裝 Tooling Binary、Contract Skill。
   4. Installer 由套件內的既有 `SKILL.md` 模板生成 Host 實體入口並注入同組 Shared、Root、必要 CLI、Skill CLI `--install` 與 State 的絕對路徑。
   5. Host 直接使用該入口，不要求固定實體目錄或 PATH 配置，也不得任意混用其他安裝的版本、資源或 Host。

| 入口 | 職責 |
| --- | --- |
| Source | 從同一原始碼樹取得版本、Skill、Shared、Global Instructions 並建置所需 binary，不依賴已發布套件。 |
| Package | 使用套件中的預編譯 binary 和其他資源，驗證套件完整性、版本、Host、平台及 binary 後交給安裝核心。 |
| Downloader | 從入口所屬的固定 Release tag 取得所選 Host 與平台的套件，驗證外部 SHA-256 及下載內容後委派 Package；原樣保留安裝選項的引數順序與邊界，不重複實作安裝邏輯。 |

5. Source 與 Package 共用該平台的安裝核心，遵循相同的安裝交易與狀態契約。

### 2.1 安裝根目錄與 Host 探索邊界

1. 安裝基底 `base_dir` 是正規化的絕對路徑。使用者可用 `--base-dir` 指定，或在互動模式選擇。預設基底為 macOS 的 `HOME` 或 Windows 的 `USERPROFILE`。
2. Codex 的 Host 目錄是 `base_dir/.agents`，Claude Code 則是 `base_dir/.claude`。安裝、State 身分驗證和交易復原共用這套路徑推導規則。舊參數 `--install-dir` 與 `--skills-dir` 均拒絕。
3. 每次安裝完整部署所選 Host 下的三個專屬目錄。重新安裝也會取代這三個目錄中的額外檔案和自訂內容。

| 相對於 Host 目錄 | 內容 |
| --- | --- |
| `agent-work-kit/` | 安裝根目錄（`install_dir`），內含 `skills/{work,tooling,shared}`、`bin/{work,skill}` 及 `install-state.json`。 |
| `skills/work/` | 由安裝器生成的 Work 入口 `SKILL.md`。 |
| `skills/tooling/` | 由安裝器生成的 Tooling 入口 `SKILL.md`。 |

4. 其他 Host、第三方 Skill、父目錄及範圍外的使用者資料須保留。第三方 Skill 的連結也在管理範圍之外。安裝器保留 Host 原生探索設定。
5. Skill CLI 的 `--install` 指向 `install_dir/skills`。Repository 與 ZIP 保留入口模板，實體入口只寫入對應的 Host 探索目錄。Shared 不建立探索入口。ZIP 中的 README 不部署至安裝根目錄。
6. 既有檔案有異動、缺漏或多出內容，或 State 缺失、無效、屬於其他安裝，皆可重新部署。安裝前仍須依第 3.3 節驗證目標安全。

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

### 2.3 共通產品契約

1. `os-scripts/common/installer/` 是雙平台共通資料的唯一權威。
   1. `options.tsv` 定義選項、別名、參數個數與值種類。`identity.tsv` 定義 Host 的相對目錄及 Global 檔名。
   2. `resources.tsv` 定義資源對應與 Manifest 邏輯路徑。`state.tsv` 定義 State 欄位、型別及語言正規化資料。
   3. `transaction.tsv` 定義必要與條件式參與者、順序及復原標記。`global-policy.tsv` 定義依啟用、互動及目標狀態決定的處理方式。
2. 契約採固定表頭、欄數、UTF-8 無 BOM、LF 且末尾有 LF。
   1. 拒絕缺漏、重複、矛盾、未知值、控制字元與越界相對路徑。
   2. 表格只承載有限宣告資料。原生載入器驗證適用資料，不求值或執行資料，不回退至其他定義。
3. Source 從 Repository 讀取契約。Package 驗證完整性後，從套件的 `installer/common/` 讀取同一來源的原始 bytes。
   1. 依入口及模組來源定位，契約缺失或無效時在變更前拒絕。
   2. Standalone Downloader 由既有封裝流程衍生下載前所需選項及 Host 資料，保留單檔交付及 Help 不下載的行為。
   3. 已安裝 Runtime 使用第 5 節的公開 State 及既有安裝資源。契約表不安裝至受管目錄。
4. 原生實作負責 argv、JSON、實體路徑、檔案權限、程序、鎖、交易、傳輸及診斷。
   1. macOS 保留 Bash 3.2 與 JXA 的既有邊界，Windows 保留 PowerShell 5.1 與 Batch 的既有邊界。
   2. 共通資料不增加 Runtime 依賴，不改變公開 CLI、State、Journal 或 Release Metadata。

## 3. 安裝核心

1. 安裝核心統籌安裝交易與邏輯職責的協作，不重複各職責的內部邏輯。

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

1. 受管理目錄須為實體目錄，或位於安全且可建立的路徑。
   1. 遇到符號連結、junction、reparse point、特殊檔案、路徑型態不符、權限不足或 binary 正在使用時，依實際原因拒絕。
   2. 安裝來源、工作目錄、交易目錄及選用的 Global Instructions 必須避開會被取代的範圍。
   3. 安裝器不得跟隨非法連結、自行提權或修改系統安全設定。
2. 互動安裝選定 Host 和基底後，先處理可安全復原的上次交易，再讀取設定。顯示三個完整路徑及取代警示，收集 Global Instructions 的獨立授權，最後統一確認一次。取消會停止本次安裝。非互動模式依參數與預設設定執行。
3. Dry Run 只預覽，遇到待復原交易時回報並退出。它不得執行復原或修改正式安裝資源。

## 4. 安裝交易

1. 三個專屬目錄是固定寫入參與者，Global Instructions 僅在安裝或取代時加入寫入。
   1. 已納入管理且內容相同的 Global Instructions 仍須驗證並反映於 Manifest。
   2. 提交前驗證正式資源，提交後發布 State。提交後的資源驗證或 State 發布失敗，須回報失敗並保留必要復原資料，不得回滾已提交內容。
   3. 已提交且驗證完成的資源不得因清理失敗而回滾。清理失敗須回報未完成及原生失敗 Exit Code（一般失敗為 1），保留必要復原資料；可附警告，但不得視為安裝成功。交易資料清除且符合第 5 節有效性條件後，才可供 Runtime 使用。
2. 安裝器定位為個人使用者安裝工具。
   1. 僅以作業系統實際使用者身分（Windows SID、macOS UID）取得單一原生安裝鎖。
   2. 同一使用者跨 Host、安裝目標及登入 Session 互斥，不同使用者使用各自獨立的安裝資源時可並行。
   3. 鎖定涵蓋可變狀態預檢、復原、交易與清理。
   4. 取得失敗安全拒絕，正常或異常退出後依原生鎖生命週期釋放。
   5. 不支援不同使用者共用同一實體安裝根目錄、Host 探索目錄或 Global Instructions 目標，不提供跨使用者目標鎖或產品級帳號隔離。
   6. 資源存取權限由作業系統管理。
3. 採用邏輯原子性，允許分階段寫入，但未提交的中間狀態不得視為有效安裝或供相依工作使用。所有必要資源及正式安裝結果通過驗證後，才能統一提交。

| 邏輯階段 | 職責 |
| --- | --- |
| Preflight | 確認環境、既有狀態、安裝目標及必要授權，不修改正式安裝內容。 |
| Prepare | 準備並驗證所有參與者的安裝資源及必要的交易資訊，不修改正式安裝內容。 |
| Apply | 將已驗證的資源寫入正式安裝目標。 |
| Verify | 驗證所有參與者的實際安裝結果及整體一致性。 |
| Commit | 統一提交正式安裝狀態，確認提交成功後才視為安裝完成。 |

4. 以上為邏輯階段，可依實作需要組織，但不得破壞其職責、必要相依順序及約束。

### 4.1 中斷與復原

1. 新交易資料放在 Host 目錄的 `.agent-work-kit-txn/`，與 `agent-work-kit/` 同層。
   1. 安裝前也要檢查舊位置 `agent-work-kit/.agent-work-kit-txn/`。
   2. 僅支援同層位置的現行格式交易復原。
   3. 偵測到舊位置的任何交易資料（含兩處同時存在）即拒絕並保留原始資料，不讀取舊 Plan、不復原或遷移。
   4. 現行位置交易若身分不符、格式不明或無法確認安全，也保留現況並回報原因。
2. 寫入前保存各參與者的原始狀態，包括目標是否存在、空目錄及原始 State 內容。原始 State 可以無效或缺失。提交決定前失敗或中斷，復原該次交易的原始狀態。提交決定後中斷，驗證已部署資源並完成 State 發布與清理。復原後的舊安裝仍須獨立通過有效性檢查。
3. Global Instructions 可能與安裝根目錄分屬不同磁碟。跨磁碟的檔案須在目標磁碟上完成安全發布，並保有可驗證的備份。交易或復原無法安全完成時，保留所需資料並回報原因。交易資料清除後，才可依第 5 節判定安裝有效。

## 5. 安裝狀態

### 5.1 State 與版本契約

1. 每組安裝的正式狀態僅有一個權威來源，對應 Runtime CLI、Shared、Skill 的同一組有效安裝及 Host。所有正式狀態及必要暫存資訊由整體交易集中管理，各元件不得獨立管理或提交安裝狀態。
2. 正式 State 位於 `install_dir/install-state.json`。八個欄位依序為 `host`、`version`、`rust_workspace_version`、`base_dir`、`global_instructions_dir`、`response_language`、`status`、`files`。
   1. 讀取正式或暫存 State 時，由 `base_dir` 與 `host` 推導路徑，核對同一組安裝的實際目標。
   2. `files` 是非空 Manifest，每筆只有唯一合法的邏輯相對路徑 `path` 和由 64 個小寫十六進位字元組成的 `sha256`。
      1. 兩個 Host 入口記為 `host-skills/work/SKILL.md` 與 `host-skills/tooling/SKILL.md`，記錄生成後的實際 SHA-256。
      2. 實體入口路徑由 Host 和基底推導。
   3. 寫入使用無 BOM 的 UTF-8、兩個空格縮排、LF 和檔尾換行。Manifest 依 `path` 的 ordinal 順序排序，每筆先寫 `path` 再寫 `sha256`。
   4. 讀取依 JSON 語意驗證，允許不同的空白、欄位及陣列順序。拒絕未知、缺少或重複的欄位、不合法的型別或值，以及缺少 `response_language` 或使用字串陣列 Manifest 的舊 State。各平台共用此契約，內部資料結構由各平台決定。
3. 發布版本以根目錄的 [`VERSION`](../../VERSION) 為準。
   1. [Rust workspace](../../cli/Cargo.toml) 版本以其 Cargo manifest 的 workspace 版本為準，兩者不得混用。
   2. 安裝狀態、發布套件與 Work／Skill CLI 的 Rust host 中繼資料須使用一致的 Rust workspace 版本語意。

### 5.2 待處理交易

1. 暫存資訊供交易判斷及必要復原使用，完成後清理。
   1. 由生成入口的 State 路徑辨識安裝根目錄，查核根目錄同層與根目錄內的 `.agent-work-kit-txn`。
   2. 存在判定包含無效或斷裂連結，不跟隨或刪除不明交易。
   3. 安裝須通過正式 State 與實際內容驗證，且兩個位置均無待處理交易，才可供 Runtime 使用。
   4. 此為現行安全規則，不是歷史格式相容。
   5. Host 負責拒絕無效安裝，不新增 Runtime CLI 的交易管理職責。

### 5.3 設定優先順序

1. 設定優先順序為明確指定的合法值、同 Host 且同基底的合法 State、安裝器預設。
   1. 沿用 State 設定時，只驗證 State 格式及安裝身分。
   2. 舊資源與 Manifest 有差異，仍可沿用設定。
   3. 沒有可沿用的設定時，預設語言為 `auto`，Global Instructions 預設啟用。

## 6. 安裝驗證

1. Source 與 Package 須依相同資源契約安裝。
   1. 驗證各支援平台及 Host 的 Work／Tooling Skill、Shared、Work／Skill CLI、契約查詢入口、安裝狀態及實際 Shared／CLI 解析的一致性。
   2. Shared 必須有唯一共用 Bootstrap，僅安裝實際存在的 Modules，且不被當成獨立 Skill。
   3. 驗證兩個 Skill 均可從同一組有效安裝獨立解析、使用 Shared 及所需 CLI，拒絕混用其他安裝或無效資源，不依賴另一 Skill 或 Global Instructions 啟用。
2. 驗證首次安裝、重新安裝與失敗復原。重新安裝依第 2.1 節重新部署三個目錄。舊版 State 不提供設定或安裝有效性證據，舊位置交易依第 4.1 節處理。安裝器不提供資料遷移或專用清理。
3. 保留套件及下載資源的完整性驗證（含既有外部 SHA-256）、使用者層級互斥、邏輯原子性、狀態提交及安全復原。Skill／Work 不強制 Fingerprint 的設計不適用於此套件完整性契約。
4. 安裝鎖驗收限於同一使用者並行拒絕、正常退出後再次取得、異常退出後再次取得，以及實際 SID／UID 的輕量識別檢查；不新增跨使用者完整並行安裝 E2E、共用目標鎖或帳號隔離測試。保留既有安裝交易、路徑安全、跨磁碟安裝及復原驗收。
5. 一般 CI 驗證三入口、雙 Host、安裝鎖、交易復原、自訂／跨本機磁碟、含空白及合法非 ASCII 路徑、安全邊界及既有 Release E2E 網路隔離。
   1. 模擬 Host 從非安裝 CWD 實際使用生成入口的路徑讀取 Bootstrap、Root、State 並執行 CLI。
   2. 不要求真實 Host 或非管理員專項驗收。

### 6.1 驗證責任

| 層級 | 責任 |
| --- | --- |
| Native Module | 共通契約載入／拒絕、Parser／Policy／State Reader／Lock／Integrity 及適用原生 Process／Console Helper 的完整正反規則，不為單一模組規則啟動完整安裝。 |
| Native Core | 每平台共用核心的安全預檢、State、設定繼承、Global、互動、完整目錄取代、各必要交易階段、首次／更新失敗、Crash／Recovery 的實際 Bytes 與清理。 |
| Entry | 三入口的實際 argv（含合法特殊字元）、Help／Dry Run／Verbose、Exit、互動／取消及下層委派；Windows Batch／PowerShell 5.1 的獨有引數、Exit 及失敗診斷。Downloader 以原生終端和可控的本機 HTTP 傳輸驗證下載中的真實進度、未知大小、固定階段訊息與中斷；Help 不下載。 |
| Source／Package／Downloader E2E | 真實 Source 原生 Build、ZIP／Checksum／傳輸、各 Host 實際安裝、代表性 rollback/crash、共存與 Network Isolation；不重跑下層完整規則。 |
| Installed Host Smoke | 部署後入口及 Runtime 使用，責任遵循 Skill 架構；Binary 身分遵循 Actions 規範。 |

1. Host-independent 完整規則歸屬 Native Module／Core，每平台完整驗證一次，不因入口或 Host 重跑。
   1. Parser 負責選項、引數與衝突。
   2. State Reader 負責語言正規化、UTF-8 限制及 Schema。
   3. Policy 負責 Global 選擇與 render。
   4. Core 負責實際設定持久化、有效同 Host／Base 繼承、互動授權與交易。
   5. 各 Host 仍必須驗證其身分、實體入口、資源、不同語言下的實際 Global Instructions 生成、自訂基底、第三方與另一安裝隔離、安全及獨立啟用。
   6. Host 特有分支、路徑或資源不得以另一 Host 結果代替。
   7. 共通變體不在每個 Host 重跑。
   8. 保留實際首次預設／明確語言／停用、有效但錯 Host／Base 的 State 不繼承、互動取消不變狀態、拒絕取代與非互動略過、停用或 relocation 舊內容及提示等必要規則。
   9. 模組或 mock 結果不得替代真實輸入與副作用。
   10. macOS Bash 3.2／JXA 與 Windows PowerShell 5.1 各自驗證第 2.3 節適用共通契約的實際載入、非法或缺失資料拒絕及原生相容性。Native Core 驗證拒絕發生於變更前及正式消費端的實際副作用；Source／Package／Downloader 依各入口驗證同源分發與消費。共用資料及獨立預期依各層責任重用，不重跑完整模組矩陣。
2. Native Core 保留所有必要 Failure／Crash 階段，包含首次 apply-host-work 失敗後三個受管目錄、State 與兩處 Transaction 的原樣／不存在狀態，更新 commit failure、commit 前後 changed-source、State publish／cleanup、原始 State 缺失／無效、外部 Global 與不可安全復原的保護。
   1. 完整目錄取代包含 install root 自訂內容、額外 Skill／Host Entry、空目錄及第三方資料保留。
   2. 恢復須比對原有／新內容與 State 的確切 Snapshot，不能只驗程序成功或 Transaction 目錄消失。
   3. 每平台保留 Package 實際 commit Failure rollback 及 Downloader 實際 verify Crash／restart 的代表性整合證據。
   4. 不按 Host 或入口複製完整交易矩陣。
   5. Windows/macOS 依相同語意命名，保留原生差異。
3. 跨 Volume／Drive 必須以真實不同檔案系統驗證自訂基底內的 Host Entry、Home Skill 入口未建立、跨磁碟 Global Instructions Backup／新 Source Bytes、Recovery 及 Temporary 清理。
   1. 僅當 Runner 沒有獨立 Home Volume／Drive（實際裝置／磁碟根判斷）時，允許明確 `[SKIP] Cross-volume recovery: No separate Home volume available.`。
   2. 不建立或掛載額外磁碟、不使用 Mock、不宣告該案例通過。
   3. 實際具備環境時必須執行完整驗證。
   4. 其他失敗、未明示的跳過、探測或建立測試目錄錯誤均不得視為成功。
   5. Windows/macOS 採相同語意。
   6. 此例外不適用 Rust Workspace／Doc Tests 或其他必要 Native 測試。
4. Source Installer 的真實離線原生 Build 與正式 CI 封裝輸入必須隔離。
   1. Source／Package 每個實際 Root 的完整 Skill Validate 一次，各 Skill 仍各自 Discover／Resolve。
   2. Producer 的完整 CLI 契約由 CLI 與 Binary Host Simulation 負責。
   3. 相同受測 Binary 身分已成立時，不在 extracted ZIP 或已安裝位置重跑等義的 CLI 契約矩陣。
   4. 各必要實體 Host／安裝位置的 Work／Skill 實際執行、非安裝 CWD、入口注入及代表性正式讀寫仍依 [Skill 架構 §7.1](../skills/architecture.md#71-host-模擬的分層) 驗證。
   5. 不用 Mock 取代原生 Lock、Process Tree／Job Object、Console、Firewall／Sandbox 或實際 ZIP 交付。
5. 更新失敗及中斷復原可沿用符合案例前置條件的已驗證安裝。
   1. 依 [CI 測試架構 §3](../github/actions/testing-architecture.md#3-ci-測試組合) 共用未變更資源，不重複建立相同 Fixture 或啟動不必要的 Installer。
   2. 每 Runner 只準備一次不變 Repository Skill Tree 的獨立預期（含原始 SKILL.md 模板 bytes），各 ZIP 與已安裝實際樹仍獨立比對，不由 Producer 或 ZIP 自證預期。
   3. 空白首次安裝、可變故障 Fixture、未知內容、不同設定與必要隔離保留獨立環境。
   4. 共存核對同 Host 不同 Base、不同 Host 同 Base、custom-first 不建立 Home 探索入口、雙向隔離及 edited Global retention。
   5. Global 依 Host／Home 而非 Base 共用，僅在前置等價時共用布局，依合法實際變更核對 Global，不省略比對。
6. Host 模擬依實際 State 的基底與 Host 核對探索目錄身分及實體目錄安全，並驗證指向另一安裝的實體入口遭拒。
   1. CI 的兩處 pending 判定共用等義存在檢查。
   2. 在適用的既有 Reader 測試驗證兩位置、斷裂連結及實際拒絕原因，Core 的真實交易與復原仍獨立驗證。
   3. Package Runner 的產物準備與重用見 [GitHub Actions 驗證規範](../github/actions/validation.md)。
7. 本節各層的承接關係遵循 [驗證責任與測試承接](../formal-verification/architecture.md#8-驗證責任與測試承接)。
   1. Native Core／Python E2E 的等義 Snapshot 優先共用既有 Python CI Helper，以完整觀測為單位而非逐檔啟動程序。
   2. 涵蓋實際 bytes、空目錄、raw State、三個受管目錄、Global 與適用 ancestor／symlink／reparse 檢查，另依第 5.4 節核對待處理交易的實際存在性。
   3. 保留平台對 unsafe 記錄與拒絕的差異及 Unicode／空白路徑，不以正式受測 verifier 當獨立 oracle。
   4. 實際安裝驗證與 Snapshot 可共用同一不變觀測的資料，仍各自執行必要 Assertion。
   5. 安裝、mutation、失敗／中斷／復原、另一 Host 操作或可能變更後重新觀測。
   6. 復原有效性由交易提交狀態及實際內容共同界定。
   7. 實體樹、ZIP 成員、外層 Checksum 及 Installed Binary 身分各有獨立責任。
8. Entry 驗證各入口獨有行為及真實委派，包含合法 argv 邊界、Help／Dry Run／Verbose、真正拒絕原因／Exit、互動／取消及 Dry Run 無 mutation／pending 拒絕。
   1. 完整 Parser 參數變體由 Native Module 負責。
   2. Downloader Native 可變 fixture 保留真實 HTTP、相對／絕對 redirect、scheme 拒絕、中斷、已知／未知 Content-Length 進度、Console／階段訊息、Help 無下載及 scratch 清理，不在實際 ZIP E2E 重做完整變體。
   3. 每平台雙 Host Downloader E2E 直接使用正式 dist 資源，共用既有 HTTP Server 初始化、Request Log／URL Mapping 方法及一次 test-only Downloader 準備。
   4. 各 Host 透過 Downloader 下載並驗證對應的正式 ZIP，再安裝並記錄耗時。
      1. 各 Host 使用獨立的 HTTP 生命週期及 Home／Temp／Install 目錄。
      2. 核對實際請求的方法、路徑、狀態與次數。
   5. 精確路徑由已驗證 Tag 與實際資產名稱動態取得，拒絕錯誤 Tag、未知路徑及 traversal，不回退 latest。
   6. 可變 Native fixture 不改正式資源。
   7. Package CLI 檢查與模擬安裝中斷是各 Host 的共用案例。
      1. 每個平台由 Codex 代表執行一次。
      2. 兩個案例重用同一份已驗證並解壓的 Codex 套件。
   8. 使用公開 Downloader 入口重啟並核對復原結果。CLI 檢查與中斷復原各自記錄平台耗時。
   9. Windows PowerShell 5.1 直接 Batch 與 cmd.exe 呼叫均依自身獨有風險驗證。
   10. Windows PowerShell 5.1 Batch 驗證重用各 Host 的已驗證 ZIP 與自訂 Base 安裝。
       1. 核對 Unicode 引數、原生 LASTEXITCODE 與實際安裝資料。
       2. 驗證 Exit 37 的 stdout／stderr 診斷及成功控制。
       3. 保留 cmd.exe 入口及 Firewall／Job Object 隔離驗證。

### 6.2 安裝測試維護

1. 新增或變更 Installer 測試前，核對現行契約、實作、現有具名案例與 Helper／參數展開。
   1. 依第 6.1 節與 [驗證責任與測試承接](../formal-verification/architecture.md#8-驗證責任與測試承接) 優先補真正缺口。
   2. 完全等義的驗證直接移除，不搬移重複 Assertion 或強迫消除指定情境數。
   3. 獨有錯誤偵測、正反資料、原生入口、原因／Exit、狀態、副作用、隔離及失敗定位仍須具備實際承接證據。
2. 僅驗證現行支援的安裝契約，不為不支援的歷史 CLI、State／Manifest、Transaction 格式、資源或工具名稱建立相容、遷移、復原或永久歷史黑名單測試。
   1. 無效 State、未知／缺少欄位、非本工具所有資料、非法連結、越界、未授權覆寫及不明交易保留等現行保護採通用語意。
   2. 舊交易位置安全拒絕屬避免誤刪的現行規則，不等同舊版復原。
3. 退役資源以現行精確預期集合、專屬目錄管理範圍、封裝白名單及未知參數／欄位契約承接，先補缺少的有效保護再移除逐一歷史名稱斷言。
   1. 取消支援時一併清理失效實作、定理、測試、Fixture、Helper、Scenario、命名及引用，保留正式歷史 Metadata 與 Actions 證據。
   2. 無等效承接的必要安全測試不得刪除。
4. 變更測試矩陣後依 [Actions 驗證規範](../github/actions/validation.md) 驗收正式執行與證據。臨時成本比較與具名承接留在 task.md，不新增永久清冊或效能 Gate。
5. 依 [Actions 驗證規範](../github/actions/validation.md#22-package-驗收與建置) 記錄 Installer Core 具名情境與 E2E 主要操作耗時。
   1. Snapshot 以完整觀測記錄次數與累計耗時。Hash 診斷採累計，保留原有輸出協定。
   2. 沿用既有 Installer 程序及階段計時。產品 Installer 維持原有行為。

## 7. 形式化規格與封裝隔離

1. 安裝身分、所有權、交易及復原契約變更依 [Lean 架構](../formal-verification/architecture.md) 核對模型與證明，原生 IO、Lock、實際 Bytes、安全邊界及跨磁碟驗證仍依第 6 節保留。Source／Package／Downloader 不依賴 Lean。
2. 正式封裝資源集合排除 Proof、`.lake/`、工具鏈及維護規範，不得因 Repository checkout 而整樹納入。
3. Lean 依共通資料的確定性投影驗證模型性質，實際原生符合性依第 6.1 節驗證，不以形式化結果替代。
