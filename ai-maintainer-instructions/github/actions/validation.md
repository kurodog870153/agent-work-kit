---
name: GitHub Actions 驗證規範
description: 使用或維護 GitHub Actions、Workflow、分支驗證、Job 相依、Runner、Artifact 或 CI 驗收證據時適用；單純需求規劃、版本摘要或不涉及 CI 的程式碼修改不適用。
metadata:
  tags:
    - github-actions
    - branch-validation
    - ci-evidence
---

# GitHub Actions 驗證規範

## 1. 驗證入口

| Workflow | 觸發及責任 |
| --- | --- |
| branch-validation.yml | 僅 workflow_dispatch 手動選取分支，呼叫共用 L01 Base Validation。 |
| validation.yml | L01：Preflight → 雙平台 CLI Producer → 雙平台 Package Consumer → Strict Evidence Gate → Confirm Base。 |
| release-candidate-validation.yml | L02：呼叫 L01 一次，再驗證 Candidate Version、Availability、Metadata／Content 與 Confirm Candidate。 |
| pr-release-validation.yml | pull_request；保留合併前完整驗證及版本、發布內容等條件。 |
| pr-release-credentials-validation.yml | 維持既有 PR Credentials 驗證。 |
| publish-release.yml | L03：呼叫 L02 一次，完整通過後才建立 Tag，使用同 Run 已驗證 Package 發布。 |

1. Branch、PR Release 與 Publish Release 各 Run 獨立完成所有適用正式驗證。
   1. 即使 SHA 相同，亦不得以其他 Run 的正式 Binary、ZIP、Test、Evidence 或 Passed 取代。
   2. 保留同 Run／SHA 的合法 Partial Re-run 與相鄰 Producer Attempt 傳遞（第 4、5 節），不新增跨 Workflow 查找、跳過、結果重用或 PR 存在判斷機制。
   3. 可信官方上游資源依各工具鏈契約取得，不等同重用本專案正式結果。
2. Branch、PR Release 與 Publish Release 重用共用 Preflight、CLI Validation、Package Validation、嚴格證據驗收與 Summary 呈現機制；不複製測試、建置或驗收邏輯。
3. 所有入口重用相同 L01。
   1. 平台無關 Python Pure／Mock／Workflow 測試由 Preflight 每 Run 一次，Native Shell／Process／Filesystem 測試只在適用平台執行。
   2. CLI Windows/macOS 並行，Package 嚴格依賴 CLI Producer，不以 Release Mode 省略驗證。
   3. 所有必要 Job 及證據成功才通過。
   4. Confirm 使用 always() 拒絕上游失敗、取消或必要 Skip。
4. Branch 不執行 PR 專屬 Version Guard、Release Metadata、Credentials 或發布操作；不新增驗證範圍選項。
5. Branch Validation 以 Ref 為群組，重新手動觸發時取消同一 Ref 的舊任務。
   1. PR Release Validation 與 PR Release Credentials Validation 各自以 PR Number 為群組，新的執行取消同一 PR、同一 Workflow 的舊任務。
   2. 各 Workflow 使用獨立群組前綴，不互相取消，不影響其他 Ref 或 PR。
6. Publish Release 維持既有 `cancel-in-progress: false` 與排程契約，不中止進行中的正式發布。
7. Job 僅直接依賴必要的相鄰前置階段，同階段雙平台並行，必要跨階段依序串接。
   1. L02、L03 各只呼叫其直接下層一次。
   2. 不得為取得傳遞性結果或 outputs 而新增跨階段 needs。
   3. 必要的 producer Attempt 經相鄰 outputs／inputs 原值傳遞。
   4. 最終 Summary Job 僅依賴 Confirm 或 Post-publish Verification，使用同 Run Jobs API 取得其他階段實際結果，缺失標示 Unavailable。
   5. 維持 always()、唯讀權限及非 Gate 責任。
8. Branch Validation 固定 Workflow 名稱為 `branch validation`，執行名稱使用 `branch validation: <branch name>`（`run-name: 'branch validation: ${{ github.ref_name }}'`），以辨識受驗分支。

## 2. 開發與驗收

1. CI 測試分層、執行組合及各領域測試責任引用依 [CI 測試架構規範](testing-architecture.md)。領域測試設計由其引用的領域架構定義；本節僅定義正式執行、驗收與證據契約。

### 2.1 Branch 與 PR 驗收

1. 尚未建立 PR 時，優先使用正式 Branch Validation；不得為個別 Issue 建立臨時 Workflow，或僅為觸發 CI 而提前建立 PR、升版或調整 Release Metadata。
2. 可依使用者授權提交待驗證 Commit；Commit 成功不等於驗收完成。
3. 驗證失敗時讀取實際 Job Log，修正後重新觸發；僅依受驗 Commit SHA 的可追溯證據判斷完成。失敗、取消、跳過的必要 Job 或缺少證據不得視為通過。
4. Branch Validation 不取代 PR 合併前驗證。
   1. 無法觸發 Workflow 時須回報限制，不自行改用臨時 Push Workflow。
   2. 新 workflow_dispatch 入口須先存在於預設分支。
   3. 正式入口已由 PR #135 部署後，開發分支應在建立 PR 前執行正式驗證。
5. 共用正式驗收證據及 Summary 契約。
   1. 依實際用途命名 Artifact，保留仍適用的保存期限，驗證 Rust、已安裝 CLI、Package 及 Checksum 等證據與受驗 SHA 一致。
   2. 不得為 Branch 另造驗收格式或放寬 PR／Release 驗收。

### 2.2 Package 驗收與建置

1. 兩平台的 Package Workflow 採相同驗收順序：原生回歸、Producer 身分驗證、套件及 Downloader 驗證、一般完整 Release E2E、報告及 Artifact。
   1. 保留跨磁碟、交易復原、安裝鎖及 Release E2E 網路隔離。
   2. 已安裝 Host 模擬必須在非安裝 CWD 使用實體 SKILL.md 注入的路徑，不以預傳 Runtime 路徑替代入口。
   3. 不要求真實 Host 或非管理員專項測試。
   4. 涉及 Host 功能感知或互動責任的需求，可依 [Skill 架構](../../skills/architecture.md) 第 7 節採可重現的具名 Host Simulation 驗收。
   5. 記錄實際情境及 CLI／狀態證據，不以整體 Job 成功推定未執行情境通過，不新增真實 AI CI Gate。
   6. 安裝鎖僅驗證同使用者互斥、正常／異常退出後重新取得及 SID／UID 輕量識別。
   7. 不新增跨使用者隔離或目標鎖測試。
2. 每平台先驗證 Installer 前置條件與 Binary Consumer，再並行執行 Installer Core 與 ZIP 打包及完整性驗證。
   1. Rust 每平台以 Clippy、Nextest（含完整編譯／Discovery／Execution）、Doc Tests 及一次 Work/Skill Release Build 驗證，不另跑 Check、Compile 或獨立 CLI Smoke。
   2. Producer 實際 Binary Simulation 成功後才交付 Binary。
   3. Package／Installer Core 重用原生受測產物，不另行建置或使用 Stub。
   4. Rust 同 Runner 依 Cargo 原生機制重用相容資源，不新增跨 Run Registry、Dependency、target、sccache 或 Cache Artifact。
   5. Source Installer 的原生 Build 另行驗證並與正式封裝產物隔離。
   6. Package Runner 在離線隔離前於 Rust Workspace 使用 `cargo fetch --locked` 準備 Source Installer 依賴，不重建封裝用 Binary。
   7. 兩 Host 各實際執行離線 Source Build，沿用相容 Cargo 原生輸出，不強制 clean、不跳過 Build 或覆寫正式 Producer。
   8. 每次確認正式 Producer 未變，依賴下載失敗不得跳過驗收。
   9. 獨立入口測試使用正式 ZIP，僅有完整替代覆蓋才能移除重複驗收。
   10. 共用案例使用一致英文名稱及 [PASS]、[FAIL]、[SKIP]，預期拒絕須辨識其原因。
   11. 非預期失敗保留診斷及非零 Exit Code，必要驗收不得以 SKIP 規避。
   12. 僅 Installer 跨 Volume／Drive 在 Runner 明確沒有獨立 Home 磁碟時依 [Installer 架構](../../release/installer-architecture.md) 允許環境相依 SKIP。
   13. Rust Workspace 無 Skip、Doc 無 Ignored，其他必要測試不得跳過。
   14. Installer Core 與 ZIP 打包各自記錄結果。兩項都通過後，才產生外層 checksum 並執行 ZIP 入口與 Downloader E2E。
   15. 安裝、共存及復原遵循 Installer 原生互斥鎖；同一 OS 使用者的安裝交易及共享可變狀態的相依操作須依序執行，保留平台網路隔離與證據驗證。獨立操作依 [CI 測試架構 §3.2](testing-architecture.md#32-既有方法與資源重用) 評估並行。
   16. 共通契約原生載入、拒絕、相容性及分發依 [Installer 架構 §6.1](../../release/installer-architecture.md#61-驗證責任) 由各平台既有 Native Module／Core 與適用入口／E2E 正式驗證。
3. Package Runner 在 Native Lock Test、Installer Core 及正式封裝前，於同一 macOS Runner 以既有 `cc -std=c11 -Wall -Wextra -Werror` 建置 native lock 一次。
   1. Native Test 實際執行並核對該產物，Core 與正式 Staging 重用同一受測 bytes（必要時安全複製）。
   2. 以既有完整性方法核對未變，缺失、無效或遭修改即拒絕，不 fallback 重新編譯。
   3. 受測產物須讓原生 UID 識別案例所需的其他測試身分可讀／執行但不可任意修改，保留安全清理。
   4. 原生鎖驗證依 Installer 架構。
   5. Source 仍獨立編譯，Windows mutex 保持原生。
   6. 每平台以一組已驗證 Producer 輸入及共用 Staging 準備 Skill、Installer、README、LICENSE、適用 lock，Hash 共用不變資源一次。
   7. 使用 Python 標準 `zipfile` 將不含 Host 專屬資訊的共用資源壓縮一次，優先重用一份共用 ZIP，只在必要時複製，再各自 Append `release-info.json`、`SHA256SUMS`，形成兩份獨立完整正式 ZIP。
   8. 中間資源不作正式資產，完成或失敗後安全清理。
   9. 保留 DEFLATE、安全且唯一成員、固定時間／權限、內容與 Manifest 契約，以各最終 ZIP bytes 產生外層 checksum。
   10. ZIP Producer 使用單一 DEFLATE Level 6，等級由 `release_package.py` 的常數管理。
       1. 正式 Runner 驗證各 Host 的 Level 6 ZIP、內外層完整性及原生安裝入口。
       2. 整體成本依 [CI 效能驗收](testing-architecture.md#42-效能驗收) 比較。
   11. Package Build phase 記錄實際封裝執行，共用輸入準備計入首個 Host 的 phase。
   12. Package Integrity phase 各自驗證實際 ZIP 完整性及受測 Binary 身分。
   13. 原生 Consumer 相容性依 Installer 架構驗證，已相容則不增加相容層。
   14. 跨 Job Consumer 與 Gate 依實際取得的產物驗證。
   15. 共通契約資料依 [Installer 架構 §2.3](../../release/installer-architecture.md#23-共通產品契約) 納入既有 Stage 及 ZIP 的受驗成員。
4. 各平台在網路隔離下執行雙 Host 的 Verify release installation。
   1. 並行準備各 Host 的正式 ZIP，分別核對外層 checksum、Host 身分與封裝完整性。
   2. 每份 ZIP 解壓一次，並驗證解壓後的檔案樹。
   3. 安裝、共存、Windows PowerShell 5.1 Batch 入口及已安裝 CLI 驗證重用適用的解壓內容與安裝環境。
   4. 保留各 ZIP 與 Installed Evidence 的身分。
   5. 驗證 Package 拒絕未知選項，以及空白環境的 Dry Run。
   6. 各案例的驗證範圍與承接規則見 [Installer 架構 §6](../../release/installer-architecture.md#6-安裝驗證)。
   7. Installed Host Simulation 可與獨立 Home 的案例同時執行。
5. 各平台以一個雙 Host Runner 執行 Downloader E2E。
   1. 使用正式 dist 的 ZIP 與外層 checksum。各 Host 使用獨立的 loopback 生命週期實際下載並安裝。
   2. 在代表性 Host 的有效安裝上驗證 Package Dry Run、更新中斷及復原。
   3. Verify release installation 與 Downloader E2E 各自保留正式 phase。
6. Package and verify ZIP 與 Verify release installation 依 [CI 效能驗收](testing-architecture.md#42-效能驗收) 記錄主要操作耗時。
   1. 平台共用操作只記一次。各 Host 的操作標明適用範圍。
   2. 沿用原有 phase 耗時及正式證據，僅補操作層診斷。

### 2.3 Python 工具鏈

1. CI 的 Python 版本固定在根目錄 [`.python-version`](../../../.python-version)。維護工具鏈時核對官方正式穩定版及適用 Runner 的可用性，使用確切版本。
   1. 優先共用既有 Setup，分離 Runtime 準備與必要的 PyYAML 安裝，只在有依賴的 Preflight 安裝。
   2. 其他 CI／Release／Summary 入口同樣使用受控版本，不以預裝 Python 推定。
   3. 保留 Action 白名單與 Preflight 安全檢查順序。
   4. Credentials 僅可使用可信 Workflow SHA 所屬版本設定與可信 Setup，不執行 PR 控制的 Action／設定、不取得額外權限。
   5. 依既有證據或相鄰 outputs 保存必要實際版本供 [Summary](summary.md) 使用，不新增 pip Cache、Job、Artifact、Gate 或正式 ZIP 欄位。

## 3. 正式驗收與 Summary 邊界

1. Branch、PR、Credentials、Publish 的 Summary 只呈現既有正式結果與可核實證據，依 [Summary 規範](summary.md) 選取來源與完成呈現。它不參與必要 Gate，也不改變驗證次序、觸發、Concurrency 或正式安全契約。
2. Strict Gate 比對雙平台實際唯一 Test Identity、Count、Result、Digest 與 Doc 統計。必要失敗、資料缺失、身分不符或任一差異均拒絕，沒有固定測試清單、數量或差異白名單。
3. Credentials 維持 pull_request_target、原有 permissions 與 Token 隔離；Secret 只供正式 Credentials Step。Summary 僅執行已核實的可信 Workflow 版本。
4. 正式 CI 不常態執行慢測試排序、Cargo Compile Timing、Process Cost Probes、Test Cost Investigation、歷史效能比較或退化警告。

## 4. 驗收證據與功能導向命名

### 4.1 證據保存與重跑

1. Artifact 保存必要正式驗收證據及建置／發布產物。
   1. Job Log 保存執行細節。
   2. Summary 僅呈現。
   3. 重用既有結構化資料，不建立平行驗收，不上傳 Summary，不保存無用途的重複 JSON、Markdown、Log 或效能調查資料。
   4. 同一 Producer 的 Rust JUnit／Doc／Phase 資料只建立一次正式 Report，先寫出包含成功或失敗的實際 JSON，再依其結果回傳正確 Exit Code，保留原診斷、always() Evidence Upload 與後續 Build／Simulation Gate。
   5. 正式消費端仍依第 5 節獨立核對。
   6. 移除被取代的報告／Enforce 入口與引用前須承接其必要正式驗收職責及唯一證據。
   7. 詳細耗時屬 Job Log 診斷。正式 phase 證據、Summary 與 Gate 沿用既有契約。
2. 證據保留受驗 Commit SHA、Run、平台及實際生產 Attempt 等必要識別。
   1. 重跑／部分重跑須選取同 Run、SHA 且仍有效的 producer 證據，不僅按當前 Attempt 或任意最新 Artifact 選取。
   2. 保留既有發布 Attempt 傳遞及完整性檢查。
   3. Rust 必要測試證據沿用 90 天期限，其餘保留適用保存契約。
   4. 歷史 Run／Artifact 依原政策到期。

### 4.2 功能命名與版本來源

1. 執行程式、函式、CLI、目錄、Workflow／Job／Step、Artifact 與資料檔依實際功能命名。
   1. Python 檔案／函式採 snake_case，Workflow 檔名、Job ID、Artifact 採 kebab-case。
   2. 避免無明確責任的命名與過時 perf／performance 名稱。
   3. 平台 Artifact 識別統一 macos-arm64、windows-x64-msvc。
   4. Rust Target 可另存於證據。
2. Artifact 名稱描述功能或資料用途，依必要性加入平台與 attempt-N 等區分。
   1. 正式 Version、Tag、Metadata 與 Asset Name 從已核實的 [版本及發布權威](../../release/release-management.md) 和實際受驗資源取得，不硬編碼特定發布版本或以任意 latest 取代。
   2. 固定合成測試資料及正式 Downloader 建置時的固定 Tag 注入不受此限制。
   3. 同步生產端、消費端、資料契約、測試、設定及現行規範，依 [CI 測試架構](testing-architecture.md#4-ci-維護與效能驗收) 清理被取代名稱及引用，保留必要安全檢查、正式 Gate 與歷史紀錄。

### 4.3 測試變更驗收

1. 新增或遷移有效測試須由正常驗證入口執行；驗收涵蓋適用資訊、六種狀態、部分證據缺失、重跑、圖表、唯一 writer 與安全邊界。以語意和可追溯實際證據驗收；模擬與真實發布分開記錄，不為驗收擅自觸發正式發布。
2. 執行身分／統計的一致性與測試保護責任的等價性為不同驗證維度；後者遵循 [驗證責任與測試承接](../../formal-verification/architecture.md#8-驗證責任與測試承接)。具名情境的執行定義、Producer／Consumer 與 Summary 共享同一現行證據契約。

## 5. Producer 與 Consumer 身分

### 5.1 Producer 與 Binary 完整性

1. CLI Producer 在相同 Run 內記錄 Commit、Platform／Target、實際 Producer Attempt、Build Environment、Work/Skill SHA256 及 Binary Simulation 證據。
   1. 受測前後檔案不得改變。
   2. Package 只能下載明確 Producer Artifact，缺失、錯誤來源或 Hash 不符時拒絕，不提供 fallback build。
2. 封裝前 Binary、ZIP 中 Binary 與各 Host 實際安裝 Binary 必須與受測 SHA256 一致。
   1. 同 Commit 不足以證明相同產物。
   2. Source Build 不以 CI Hash 代替其自身原生驗證，也不得覆蓋正式封裝輸入。
   3. Python CI 的等義 Hash／Manifest／Integrity 方法優先使用既有權威 `release_package_integrity.py`，區分包內 `SHA256SUMS`、外層 `SHA256SUMS.txt` 與 Binary Identity 的格式、成員及身分責任。
   4. 同一不變觀測可直接重用已驗證 entries、解析結果與 Hash，不重讀相同 bytes。
   5. 正式 Producer／Consumer、解壓後實體樹、下載後套件、安裝後資源、Strict Gate、發布及發布後等不同信任邊界或可能變更後，仍獨立驗證實際資源。
   6. 原生 Installer 不依賴 Python，不以 CI Manifest、名稱、mtime 或大小代替實際驗證。

### 5.2 嚴格驗收與 Summary

1. Strict Evidence Gate 直接核對同 Run 的實際 Rust、Binary、ZIP／Checksum 與 Installed 證據。
   1. 必要具名情境從受驗版本現行執行定義取得，不能由 Evidence 自述必要清單證明完整。
   2. JUnit／Doc／Phase 非空、唯一、統計一致、完整 scope、無必要 failed/skipped/ignored 才通過。
   3. 以既有 Package Validation Artifact 驗證 Installer 結果。
      1. 核對實際 Producer Attempt、Commit、Run、平台與 Exit Code。
      2. Installer Core 須提供單一跨磁碟結果。
      3. 各平台須提供原生鎖定結果。Windows 另須提供各 Host 的 PowerShell 5.1 Batch 結果。
   4. 只接受實際 Passed 或上述明確環境 SKIP，缺失、重複、其他 SKIP、失敗或來源錯誤拒絕。
   5. 不新增 Job／Artifact。
2. Artifact 名稱統一反映功能、平台及實際生產 Attempt。
   1. Package 不依 Branch／PR／Publish 分流。
   2. 部分 Re-run 只接受同 Run／SHA 的有效原 Producer，經相鄰 outputs 原值傳遞 Attempt，不按 latest 任意選取或跨 Run 重用。
3. Summary 讀取正式 Gate 與當次實際證據，呈現 Binary Identity、跨平台差異及 Installed Smoke；不自行創造成功、不顯示已移除階段，不新增獨立 Summary Artifact、平行驗收框架或永久 Test Registry。

## 6. Lean 正式驗證

1. L01 Ubuntu Preflight 使用固定工具鏈執行依賴準備、乾淨專案建置、公理與 Kernel 完整性檢查，細節依 [Lean 架構](../../formal-verification/architecture.md)。必要 Step 失敗須沿既有相鄰相依與 Confirm 傳遞，不增加 Job／Artifact 或平行 Gate，不取代既有 Python、Rust、Native、Host Simulation 與交付驗證。
2. Installer 共通來源與單一平台無關 Lean 投影的一致性及必要性質依 [Lean 架構 §2.2](../../formal-verification/architecture.md#22-installer-共通契約) 由既有 Proof Integrity 驗證；原生符合性與交付驗證依第 2.2 節承接。
3. 以實際受驗 SHA 的 Run／Attempt／Step／Log 驗收，Lean 統計與 Rust Identity／Count／Digest／Doc 分開。
