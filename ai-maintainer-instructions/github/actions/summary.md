---
name: GitHub Actions Summary 規範
description: 維護 Branch、PR、Credentials 或 Publish 的 GitHub Step Summary、資料來源、Python Package、呈現與測試時適用；正式驗證及發布政策由各自領域規範管理。
metadata:
  tags:
    - github-actions
    - workflow-summary
    - ci-evidence
---

# GitHub Actions Summary 規範

## 1. 入口與執行

### 1.1 Workflow 入口與輸出

1. Branch、PR Release、PR Release Credentials 與 Publish 各由其外層 Workflow 每次 Attempt 在可執行時產生一份 Summary。
   1. 內層共用 Workflow 不產生 Summary。
   2. 正式相依、權限及 Gate 由 [Actions 驗證規範](validation.md) 定義。
2. 使用 `python3 -B -m workflow_summary`，從共用 Enum 選擇唯一 positional 參數 `branch`、`pr`、`publish` 或 `credentials`。
   1. Repository 模式的工作目錄為 `.github/scripts/ci`，從 GitHub 原生環境與 event payload 讀取執行資訊，以 `GITHUB_WORKSPACE` 取得 Repository Root、`NEEDS_JSON` 取得正式直接前置結果、`GH_TOKEN` 執行必要唯讀查詢。
3. Markdown 完整組合後以 UTF-8 對 `GITHUB_STEP_SUMMARY` 追加寫入一次。
   1. 正常產生時，即使正式結果失敗、取消或資料不完整，CLI 仍以 0 結束。
   2. 非法參數由 argparse 回傳 2，實際載入、呈現及寫入錯誤以安全診斷及非零結束。
   3. 強制中斷可能沒有 Summary，無跨 Workflow 補償。

### 1.2 Credentials 入口與來源

1. Credentials 採 Public Repository 的匿名 HTTPS Git Fetch，以 `GITHUB_REPOSITORY`、完整 `github.workflow_sha`、depth=1、blob:none 與僅 Package 的 sparse checkout 取得可信程式。
   1. 每次使用 `RUNNER_TEMP` 獨立目錄，隔離 Git 設定、helper、hooks、協定及環境，排除 symlink，並在確認 HEAD 等於信任 SHA 後，只將該 Package 提供給隔離 Python 工作目錄。
   2. Fetch、核對或載入失敗即停止，不退回浮動來源。
   3. 一般成功或失敗後清理暫存。
   4. Public 前提改變須重新決策，不能自動擴權。
2. Credentials 讀取 `CREDENTIALS_RESULT`（正式 Step outcome）、`CREDENTIALS_STARTED` 與 `WORKFLOW_SHA`。
   1. 不載入外部驗證模組，不讀 Jobs API、Artifact 或 Checkout Metadata。
   2. Trusted Bootstrap 不取得 Token、Authorization Header 或 PR 程式。
   3. Release Admin Secret 只供正式 Credential Step。

## 2. Python 責任邊界

1. `__main__` 管理 CLI，`generate` 協調 Context、Sources、Normalization、Rendering 及唯一 Writer，`context` 集中解析 GitHub 環境。
   1. Package 初始化不執行 I/O，Credentials 延遲載入適用模組。
2. `models` 使用標準庫 Dataclass、Enum 與必要型別，保存可信來源及狀態，優先用 frozen、tuple 保護提交給 Renderer 的資料。
   1. Raw JSON/API dict 限來源及正規化邊界。
   2. 適用但無證據的欄位保留狀態，僅不適用章節省略。
3. `sources` 取得並驗證資料來源。
   1. `normalization` 無 I/O，組合驗收狀態、證據、統計、比較及 Diagnostics。
   2. `rendering` 只消費正規化 Model。
   3. 三者不互相依賴實作，必要協調回到 `generate`。
   4. Models 不反向依賴功能模組。
   5. 使用標準庫與現有正式純函式，維持單一 Renderer、無平行 Validator、無相容轉呼叫或循環依賴。

## 3. 結果、來源與統計

### 3.1 結果與狀態

1. Validation Result 只取正式 Branch Confirm Base、PR Confirm Candidate、Publish Post-publication Verification 或 Credentials Step。
   1. Completeness 獨立反映必要 Summary 資料是否可信完整。
   2. 可信 Failed 可 Complete，Passed 可 Incomplete。
   3. Publication Status 獨立表示 Not Published、Draft、Published 或 Unavailable。
2. Validation 狀態使用 Passed、Failed、Skipped、Cancelled、Timed out、Unavailable、N/A。
   1. 資料使用 Available、Unavailable、Not Executed、Not Measured、N/A。
   2. 比較使用 Matched、Mismatch、Unavailable、Not Executed、N/A。
   3. 保留實際零值及失敗結果。
   4. 完整 Job 的結果不推定細項通過，優先採 Step outcome 或直接正式證據。
   5. 已確認上游阻斷可顯示 Skipped／Not Executed。
   6. Installer Validation 區分雙平台共通、平台專屬及共通環境條件式驗證。
      1. 只有雙平台共同適用且語意等義的結果並列比較，包含 Installer Core 與 Installer E2E。
      2. 平台專屬結果包含 macOS UID Lock、Windows SID Mutex 及各 Host 的 Windows PowerShell 5.1 Batch，各自在適用平台獨立呈現，取自適用的正式 Package phase；不得以 N/A 填充雙平台比較表。
      3. 跨磁碟復原是雙平台共同適用的環境條件式驗證，依 Installer Core 證據列於共通比較；僅在缺少獨立 Home 磁碟時附實際原因標記 Skip，不視為通過或平台專屬驗證。
   7. 平台無關的驗證（含 Lean Proof Integrity）獨立呈現一次，不複製至各平台比較。其他真正不適用的欄位仍依本節既有狀態契約呈現。

### 3.2 證據來源與重用

1. 區分 Workflow Attempt、實際 Job Attempt 與各正式 Producer Attempt。
   1. Jobs API 使用 latest snapshot，必要時有界重試及按 Attempt 回查比對 Job ID。
      1. 較新資料無法確認時不可用舊成功補空。
   2. Artifact 優先綁定可核實相鄰 outputs 與消費關係，只接受同 Repository、Run、SHA 的合法原 Producer，舊 Attempt 標 Reused。
      1. 只有已確認相鄰 outputs 才代表正式消費來源。
   3. terminal 確認失敗、取消或跳過且無已供應的消費 Attempt 時，可依已核實實際 Job ID／Attempt、適用執行 Step 與成功上傳 Step，讀取同 Run 的 exact Artifact 並標記 Observed。
      1. Observed 不代表正式消費，保留已完成及可信失敗的 phase，不能替換已提供但錯誤的 Attempt，也不能用舊成功掩蓋較新失敗或未確認來源。
      2. 已確認未執行的階段不因未產生 Artifact 推定缺失。
      3. 來源不明仍為 Unavailable。
   4. 依證據契約核對適用 Commit、Checkout Commit、Platform、Target、Host、Phase、Version、Tag、Digest 及 Schema。
      1. 歧義、重複、錯誤與缺失記入 Diagnostics。
   5. Job 結果可保留已觀測的 conclusion。
      1. 未核實 Attempt 時，標記 Unresolved Producer Attempt、不使用其時間，未經確認的 Step 成功不可採信，也不能由舊 Producer 成功補足。
      2. 對個別 Host/Phase，只採其自身可信紀錄。
      3. 父階段取消或失敗不能複製其 Result 或 Duration，確定未執行時才標 Skipped/Not Executed。
2. 重用正式結構化證據、單次執行的下載及解析結果，下載必要 Artifact、讀取必要 JSON／ZIP Metadata 並清理暫存。
   1. 保留既有證據契約、Artifact、保存期限、Job Log 及正式 Gate。
   2. 必要 Python 版本欄位依第 3.5 節同步生產與消費端。
   3. Binary Host Simulation 讀取既有獨立 Artifact。
   4. 其無獨立身分欄位時以 exact Run／Attempt／Platform artifact envelope 綁定，使用既有純具名情境完整性函式。
   5. 可使用同 Producer 的有效內嵌 Simulation。
   6. 兩份資料均存在時核對一致，錯誤或矛盾不可用單純 Binary status/hash 補成功。
   7. 時間只使用同 Attempt 的實際 Step 時戳或適用測量。
   8. Rust report 核對 checkout_commit、Target，Binary Identity 重用現有純身分契約，不重讀或重新雜湊 Binary。
   9. Base 與 Publish 共用原 Package Checksum Artifact 的單次下載及解析快取。
   10. 完整 Producer→Package→Installed 比較綁定實際同平台、Host、Package Attempt、原 ZIP 名稱與 Manifest SHA256、已驗證 Installed Binary/Simulation 及正式 Checksum Step。
   11. 僅正式已確認的消費來源可證明完整 Matched。
   12. 矛盾為 Mismatch，不足為 Unavailable，確定未執行為 Not Executed。
   13. 不得重新雜湊 ZIP 或重跑正式驗證。
   14. 避免以非結構化 Log 重建證據、增加傳遞依賴、永久 Cache 或 Summary Artifact。

### 3.3 Rust 測試統計

1. Rust Workspace 與 Doc 統計各自呈現，保留可信的 Total、Passed、Failed 與 Skipped 或 Ignored。
   1. 比較雙平台實際測試 identity、count、outcome、digest 與 Doc 統計。
   2. Workspace 與 Doc 的已確認未執行狀態分開。
   3. 缺失不可補零，無固定測試清單、歷史案例數或差異白名單。

### 3.4 候選版本與發布證據

1. PR／Publish 候選分別讀取固定 baseline 與受驗 commit 的 Project `VERSION`、Rust Workspace Cargo 版本及受驗 Commit 的 Release Metadata title。
   1. 版本 baseline 由 PR base.sha 或 push.before 決定，發布 baseline 由可信 Release Content 取得。
   2. 候選使用 `cli/Cargo.toml`。
   3. 歷史 baseline 只有在固定 Commit 的 Git tree 確認新路徑不存在且舊路徑存在時，才讀取 `rust/Cargo.toml`。
   4. 路徑歧義、缺失、格式無效及 Git 查詢失敗均呈現 Unavailable 與適用的 Diagnostics。
   5. 顯示實際候選版本變化與候選 Tag，所有發布副作用以獨立正式證據確認。
2. Publish 重用 Release Content、可核實的 Signed Assets、Verification 報告及必要唯讀 Release 狀態。
   1. 既有相鄰 Job 原值傳遞 CLI／Package Producer Attempt、Release Content／Signed Assets Attempt、Version／Tag 與 Signed Manifest Digest，最終 Summary 只讀 `verify-published-release` 的直接 outputs。
      1. 依同 Run 已確認 Attempt 讀取原 Package Checksum 與 Signed Manifest，核對 Manifest Digest、原 ZIP Hash 及正式 Verification 報告的 Asset／Check 預期 Hash。
      2. 不得以最新 Job、Artifact 或固定 Attempt 推定消費來源。
      3. 缺失或矛盾標示 Incomplete 並保留可確認結果，不重新雜湊 ZIP 或重跑正式 Validator。
   2. 使用固定候選 Tag 取得完整分頁的 Release 狀態，即使前置未產生 Artifact。
      1. 查詢失敗、格式錯誤、重複與成功但未列出必須分離。
      2. 唯讀 Token 可能看不到 Draft。
      3. 只有可信首次 Attempt 的正式 Candidate Availability 已通過、Draft／Publish 已確認未執行且沒有來源矛盾，才可將未列出呈現 Not Published。
      4. Candidate 失敗或未知時不能排除其他 Run 的不可見 Draft，已確認 Draft 建立且 Publish 未執行可呈現 Draft。
      5. 可能有發布副作用或既有 Draft 而無法確認時保留 Unavailable。
      6. 實際 Tag 需有 Tag 建立或已確認 Release 的證據，不從候選版本或報告預期 Tag 推定。
   3. 已確認 Post-publish 驗證未執行且無矛盾時，明細與統計用 Skipped／Not Executed，不補零。
      1. 只為已確認的 Release 顯示 URL。
      2. 依受驗版本既有 `expected_assets(version)` 與實際 checks 計算 Digest、Attestation、Downloader 及 Failure Records。
      3. 缺失或部分資料保留可證明的結果。
      4. 已確認 Producer 跳過且未提供身分或紀錄時，不把應有的未執行當作 Evidence Issue。
      5. 已提供但不合法的身分或矛盾紀錄不可忽略。
      6. Verification Job 已執行時仍須驗證其 Report，即使 post-publish Step 被跳過。
      7. 必要 Published Release Baseline、Included Commits、已列出的 Release URL 及 Failure Records 形狀、唯一性缺失或矛盾均記錄 Evidence Issue。
      8. 不輸出原始 failure reason 內容、不以缺失或重複補零。
   4. 明細列出每個 Asset、適用 ZIP、各平台固定版本／Latest URL 與驗證來源。
      1. Summary 不重新執行正式發布驗證或發布作業。

### 3.5 Lean 與 Python 工具鏈

1. Lean 工具鏈版本取自受驗 Commit 的 `formal-verification/lean-toolchain`。
   1. 安裝與證明檢查的結果各取同 Run／SHA 且已核實 Attempt 的實際 Step outcome。
   2. Lean 模組、定理與完整性輸出只保存在正式 Job Log，排除於 Rust Workspace／Doc 統計及 Artifact。
   3. 正式 Gate 與信任邊界依 [Lean 架構](../../formal-verification/architecture.md) 及 [Actions 驗證規範](validation.md)。
2. Python 版本使用實際執行的 Runtime（例如 `platform.python_version()`），分別對應 Preflight、各平台 CLI／Package、其他適用 CI／Release 階段及 Summary 自身。
   1. Setup 權威依 [Actions 驗證規範 §2](validation.md#2-開發與驗收)。
   2. 優先讀取既有 Preflight 資料、CLI environment.json、Package Validation Evidence、既有可信相鄰 outputs 或 Summary 自身實際 Runtime，按本節來源規則綁定 Run／SHA／實際 Job 或 Producer Attempt 及適用平台。
   3. 不得以配置版本、Runner 標籤、另一 Job／Host 或舊 Attempt 推定，不用非結構化 Log 重建證據。
   4. 適用但缺失、格式無效、來源不明或矛盾時為 Unavailable 與 Evidence Issues，確定未執行為 Not Executed，保留其他可信結果。
   5. 不增加 Gate。
   6. Credentials 僅呈現其可信 Summary 實際 Runtime（不讀 PR 設定、Jobs API、Artifact 或外部驗證模組），既有 Secret 與信任 SHA 邊界不變。
   7. 不新增 Artifact、Job 或正式 ZIP `release-info.json` 欄位。

## 4. 呈現

### 4.1 文件結構與驗收明細

1. 共用英文文件，唯一 H1、連續編號 H2、子節 H3／H4、純文字狀態、數值靠右，順序 macOS／Windows 與 Codex／Claude。
   1. 所有含長條的耗時表格，長條與耗時同欄靠左。
   2. Header 顯示驗收結果、完整性、與入口相關的 Ref／SHA／PR、Run／Attempt、可信來源及可取得時間。
2. 第一節為 Validation Overview。
   1. Branch 顯示 Base Validation、Test Statistics、Execution Duration、Runner Environment 及有資料的 Diagnostics。
   2. PR 加入 Release Candidate Validation。
   3. Publish 再加入 Release Publication。
   4. Credentials 只顯示自己的正式結果及 Scope、Execution Duration 與適用 Diagnostics。
   5. Credentials Scope 說明 Token Availability、Release Administration Access、Immutable Releases Configuration，個別項目不從 fail-fast 結果推測。
3. Base 區分 Preflight、CLI Phases、Package／Checksum、Installer 共通／平台專屬／環境條件驗證、Binary Host Simulation 與逐 Host Installed Smoke，呈現 Producer／ZIP／Installed Binary 身分及 Strict Gate。
   1. Preflight 顯示 `Pinned Lean version`，並分列 `Lean Toolchain` 與 `Lean Proofs and Integrity`。
   2. 版本缺失或格式無法辨識時顯示 Unavailable，Step 結果依第 3 節的來源與狀態規則呈現。
   3. 退役 Check、額外 Compile、獨立 CLI Smoke 與重複 Build 不出現。

### 4.2 耗時與 Runner 環境

1. 以當前 Attempt API 時間或 Credentials Start 計算截至 Summary 生成的時間，不累加平行或前一 Attempt。
   1. 共享 Job 用數值，跨平台比較以每區共用比例尺的 Markdown 長條與數值，最多 20 格。
   2. 保留實測零與短耗時，API 秒級時間用近似標示。
   3. Runner Environment 分開呈現各適用階段的實際 Python 版本（Credentials 於自身 Workflow Information 顯示）。
   4. CLI／Package Runner 環境分開，Package 原有環境欄位讀兩個 Host 的 ZIP Metadata，只保留共同可信欄位。
   5. Python 來源依第 3.5 節，不由 ZIP Metadata 推定。
   6. 必要欄位缺失、來源矛盾或實際執行的必要 Job／Phase 耗時無法確認均加入 Evidence Issues，使 Completeness 為 Incomplete。
   7. 保留其他可信欄位、正式 Result 與實際合法的 Not Executed／Not Measured／N/A。
   8. 操作層診斷不納入 Summary 耗時表。

### 4.3 摺疊明細與輸出預算

1. 主要結果可見。
   1. 證據來源、驗證明細、階段耗時、Runner 環境與大量診斷用原生 details，僅相關失敗、缺失或衝突觸發展開。
   2. 合法環境例外及預期未測量不自動展開。
   3. Diagnostics 顯示去重的 Validation Failures、Consistency Mismatches、Evidence Issues、Environmental Exceptions，保留固定原因、影響範圍及來源。
   4. 只產生可驗證的 GitHub 連結，使用安全 Markdown／HTML escaping，禁止原始 stderr、Log、API 回應與敏感文字。
2. 全文件共用 UTF-8 輸出預算，優先保存主要結果、核心 Context、統計、異常筆數及必要來源。
   1. 超量時整筆或整塊省略詳細資料並附數量與來源，避免截斷 Markdown。
   2. 裁減已取得的可信資料不改變 Completeness。
   3. 無圖檔、JS、CSS、第三方繪圖或效能 Gate。

## 5. 測試與維護

1. `.github/scripts/tests/ci/test_workflow_summary/` 按責任分組，使用既有 Preflight unittest discovery 一次執行。
   1. 共用 Fixture 採可覆寫的合成輸入，每次建立新物件。
   2. 保留 Model、狀態、比較、格式純測試，模擬 API／Artifact／Attempt，真實 Python module／Writer、實際 Credentials Bootstrap 與 Workflow Contract 測試。
2. 四種文件需驗證章節、適用範圍、合法環境 Skip、可信失敗、缺失／資料衝突、重跑來源、受信任 SHA、安全 escaping、退出碼及裁減。
   1. 以有效斷言維護覆蓋，只有替代覆蓋確認後才移除舊測試及實作。
   2. 跨模組來源、狀態與完整性問題優先使用正式 Collector→Normalization→Rendering 路徑的整合正反向測試，只 mock 外部 Job/API/Git/Artifact I/O，重用合成 Fixture，不為每個反例新增 Test Method 或重複正式 Validator。
   3. 使用合成 Secret 與模擬服務。
   4. 正式 Runner、Credentials Workflow SHA、發布及 GitHub 原生渲染由實際適用事件的驗收證據確認。
3. 結果呈現、來源一致性及資料完整性各有保護責任；一般失敗狀態不等於特定證據錯誤已被識別。其承接關係遵循 [驗證責任與測試承接](../../formal-verification/architecture.md#8-驗證責任與測試承接)，Summary 維持非 Gate 的呈現職責。
