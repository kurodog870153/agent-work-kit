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

1. Branch 與 PR Validation 各自獨立，不新增跨 Workflow 跳過、結果重用或 PR 存在判斷機制。
2. Branch 與 PR 重用共用 Preflight、CLI Validation、Package Validation、嚴格證據驗收與 Summary 呈現機制；不複製測試、建置或驗收邏輯。
3. 所有入口重用相同 L01；平台無關 Python Pure／Mock／Workflow 測試由 Preflight 每 Run 一次，Native Shell／Process／Filesystem 測試只在適用平台執行。CLI Windows/macOS 並行，Package 嚴格依賴 CLI Producer，不以 Release Mode 省略驗證。所有必要 Job 及證據成功才通過；Confirm 使用 always() 拒絕上游失敗、取消或必要 Skip。
4. Branch 不執行 PR 專屬 Version Guard、Release Metadata、Credentials 或發布操作；不新增驗證範圍選項。
5. Branch Validation 以 Ref 為群組，重新手動觸發時取消同一 Ref 的舊任務；PR Release Validation 與 PR Release Credentials Validation 各自以 PR Number 為群組，新的執行取消同一 PR、同一 Workflow 的舊任務。各 Workflow 使用獨立群組前綴，不互相取消，不影響其他 Ref 或 PR。
6. Publish Release 維持既有 `cancel-in-progress: false` 與排程契約，不中止進行中的正式發布。

7. Job 僅直接依賴必要的相鄰前置階段，同階段雙平台並行，必要跨階段依序串接；L02、L03 各只呼叫其直接下層一次。不得為取得傳遞性結果或 outputs 而新增跨階段 needs；必要的 producer Attempt 經相鄰 outputs／inputs 原值傳遞。最終 Summary Job 僅依賴 Confirm 或 Post-publish Verification，使用同 Run Jobs API 取得其他階段實際結果，缺失標示 Unavailable；維持 always()、唯讀權限及非 Gate 責任。

8. Branch Validation 固定 Workflow 名稱為 `branch validation`，執行名稱使用 `branch validation: <branch name>`（`run-name: 'branch validation: ${{ github.ref_name }}'`），以辨識受驗分支。

## 2. 開發與驗收

CI 測試分層、執行組合及各領域測試責任引用依 [CI 測試架構規範](testing-architecture.md)。領域測試設計由其引用的領域架構定義；本節僅定義正式執行、驗收與證據契約。

1. 尚未建立 PR 時，優先使用正式 Branch Validation；不得為個別 Issue 建立臨時 Workflow，或僅為觸發 CI 而提前建立 PR、升版或調整 Release Metadata。
2. 可依使用者授權提交待驗證 Commit；Commit 成功不等於驗收完成。
3. 驗證失敗時讀取實際 Job Log，修正後重新觸發；僅依受驗 Commit SHA 的可追溯證據判斷完成。失敗、取消、跳過的必要 Job 或缺少證據不得視為通過。
4. Branch Validation 不取代 PR 合併前驗證；無法觸發 Workflow 時須回報限制，不自行改用臨時 Push Workflow。新 workflow_dispatch 入口須先存在於預設分支；正式入口已由 PR #135 部署後，開發分支應在建立 PR 前執行正式驗證。
5. 共用正式驗收證據及 Summary 契約；依實際用途命名 Artifact，保留仍適用的保存期限，驗證 Rust、已安裝 CLI、Package 及 Checksum 等證據與受驗 SHA 一致。不得為 Branch 另造驗收格式或放寬 PR／Release 驗收。
6. 兩平台的 Package Workflow 採相同驗收順序：原生回歸、Producer 身分驗證、套件及 Downloader 驗證、一般完整 Release E2E、報告及 Artifact。保留跨磁碟、交易復原、安裝鎖及 Release E2E 網路隔離。已安裝 Host 模擬必須在非安裝 CWD 使用實體 SKILL.md 注入的路徑，不以預傳 Runtime 路徑替代入口；不要求真實 Host 或非管理員專項測試。涉及 Host 功能感知或互動責任的需求，可依 [Skill 架構](../../skills/architecture.md) 第 7 節採可重現的具名 Host Simulation 驗收；記錄實際情境及 CLI／狀態證據，不以整體 Job 成功推定未執行情境通過，不新增真實 AI CI Gate。安裝鎖僅驗證同使用者互斥、正常／異常退出後重新取得及 SID／UID 輕量識別；不新增跨使用者隔離或目標鎖測試。

7. Installer prerequisite、Validated Binary Consumer、Installer Core、Package Build/Integrity、Downloader E2E、Release Installation E2E、證據及 Artifact 依相同邏輯順序執行。Rust 每平台以 Clippy、Nextest（含完整編譯／Discovery／Execution）、Doc Tests 及一次 Work/Skill Release Build 驗證，不另跑 Check、Compile 或獨立 CLI Smoke。Producer 實際 Binary Simulation 成功後才交付 Binary；Package／Installer Core 重用原生受測產物，不另行建置或使用 Stub。Source Installer 的原生 Build 另行驗證並與正式封裝產物隔離。Package Runner 在離線隔離前於 Rust Workspace 使用 `cargo fetch --locked` 準備 Source Installer 依賴，不重建封裝用 Binary；實際 Source Build 仍於離線隔離中執行，依賴下載失敗不得跳過驗收。獨立入口測試使用正式 ZIP，僅有完整替代覆蓋才能移除重複驗收。共用案例使用一致英文名稱及 [PASS]、[FAIL]、[SKIP]，預期拒絕須辨識其原因；非預期失敗保留診斷及非零 Exit Code，必要驗收不得以 SKIP 規避；僅 Installer 跨 Volume／Drive 在 Runner 明確沒有獨立 Home 磁碟時依 [Installer 架構](../../release/installer-architecture.md) 允許環境相依 SKIP。Rust Workspace 無 Skip、Doc 無 Ignored，其他必要測試不得跳過。

8. Package and verify ZIP 每平台以一組已驗證的 Producer 輸入，準備共用的 Skill、Installer、README、LICENSE 與適用的 macOS native lock 產物。各 Host 分別寫入 release-info、Manifest、正式 ZIP 與外層 checksum。Package Build phase 記錄實際封裝執行，共用輸入準備計入首個 Host 的 phase。Package Integrity phase 從實際 ZIP 核對完整性及已驗證的 Binary 身分。Windows PowerShell 5.1 直接 Batch 入口使用這兩份正式 ZIP，獨立驗證引數、原生退出碼、輸出診斷與正式安裝結果。跨 Job 的 Consumer 與 Gate 依各自取得的實際產物驗證。
9. Verify release installation 在各平台的網路隔離範圍內啟動一個雙 Host Runner。Runner 分別核對正式 ZIP 的外層 checksum、Host 身分及封裝完整性，各解壓一次並驗證實體樹。各 Host 的安裝、共存及已安裝 CLI 驗證共用各自的解壓輸入，保留各 ZIP 與 Installed Evidence 的身分。Downloader 在獨立的 loopback 生命週期實際下載並安裝各 Host 的正式 ZIP。每平台執行一次更新中斷及復原，沿用代表性 Host 首次下載建立的有效安裝。

## 3. 正式驗收與 Summary 邊界

1. Branch、PR、Credentials、Publish 的 Summary 只呈現既有正式結果與可核實證據，依 [Summary 規範](summary.md) 選取來源與完成呈現。它不參與必要 Gate，也不改變驗證次序、觸發、Concurrency 或正式安全契約。
2. Strict Gate 比對雙平台實際唯一 Test Identity、Count、Result、Digest 與 Doc 統計。必要失敗、資料缺失、身分不符或任一差異均拒絕，沒有固定測試清單、數量或差異白名單。
3. Credentials 維持 pull_request_target、原有 permissions 與 Token 隔離；Secret 只供正式 Credentials Step。Summary 僅執行已核實的可信 Workflow 版本。
4. 正式 CI 不常態執行慢測試排序、Cargo Compile Timing、Process Cost Probes、Test Cost Investigation、歷史效能比較或退化警告。

## 4. 驗收證據與功能導向命名

1. Artifact 保存必要正式驗收證據及建置／發布產物；Job Log 保存執行細節；Summary 僅呈現。重用既有結構化資料，不建立平行驗收，不上傳 Summary，不保存無用途的重複 JSON、Markdown、Log 或效能調查資料。移除舊報告前須遷移其必要正式驗收職責及唯一證據。
2. 證據保留受驗 Commit SHA、Run、平台及實際生產 Attempt 等必要識別；重跑／部分重跑須選取同 Run、SHA 且仍有效的 producer 證據，不僅按當前 Attempt 或任意最新 Artifact 選取。保留既有發布 Attempt 傳遞及完整性檢查；Rust 必要測試證據沿用 90 天期限，其餘保留適用保存契約。歷史 Run／Artifact 依原政策到期。
3. 執行程式、函式、CLI、目錄、Workflow／Job／Step、Artifact 與資料檔依實際功能命名。Python 檔案／函式採 snake_case，Workflow 檔名、Job ID、Artifact 採 kebab-case；避免無明確責任的命名與過時 perf／performance 名稱。平台 Artifact 識別統一 macos-arm64、windows-x64-msvc；Rust Target 可另存於證據。
4. Artifact 名稱描述功能或資料用途，依必要性加入平台與 attempt-N 等區分；同步生產端、消費端、資料契約、測試、設定及現行規範，不保留無必要舊名稱、相容空殼或無使用者的資源。移除前檢查有效依賴，保留必要安全檢查、正式 Gate、測試及歷史紀錄。
5. 新增或遷移有效測試須由正常驗證入口執行；驗收涵蓋適用資訊、六種狀態、部分證據缺失、重跑、圖表、唯一 writer 與安全邊界。以語意和可追溯實際證據驗收；模擬與真實發布分開記錄，不為驗收擅自觸發正式發布。
6. 執行身分／統計的一致性與測試保護責任的等價性為不同驗證維度；後者遵循 [驗證責任與測試承接](../../formal-verification/architecture.md#8-驗證責任與測試承接)。具名情境的執行定義、Producer／Consumer 與 Summary 共享同一現行證據契約。

## 5. Producer 與 Consumer 身分

1. CLI Producer 在相同 Run 內記錄 Commit、Platform／Target、實際 Producer Attempt、Build Environment、Work/Skill SHA256 及 Binary Simulation 證據；受測前後檔案不得改變。Package 只能下載明確 Producer Artifact，缺失、錯誤來源或 Hash 不符時拒絕，不提供 fallback build。
2. 封裝前 Binary、ZIP 中 Binary 與各 Host 實際安裝 Binary 必須與受測 SHA256 一致；同 Commit 不足以證明相同產物。Source Build 不以 CI Hash 代替其自身原生驗證，也不得覆蓋正式封裝輸入。
3. Strict Evidence Gate 直接核對同 Run 的實際 Rust、Binary、ZIP／Checksum 與 Installed 證據；必要具名情境從受驗版本現行執行定義取得，不能由 Evidence 自述必要清單證明完整。JUnit／Doc／Phase 非空、唯一、統計一致、完整 scope、無必要 failed/skipped/ignored 才通過。沿用 Package Validation Artifact 的 Installer Core 結果，按實際 Package Producer Attempt 核對 Commit／Run／Platform／Exit Code、單一跨磁碟結果；只接受實際 Passed 或上述明確環境 SKIP，缺失、重複、其他 SKIP、失敗或來源錯誤拒絕。不新增 Job／Artifact。
4. Artifact 名稱統一反映功能、平台及實際生產 Attempt；Package 不依 Branch／PR／Publish 分流。部分 Re-run 只接受同 Run／SHA 的有效原 Producer，經相鄰 outputs 原值傳遞 Attempt，不按 latest 任意選取或跨 Run 重用。
5. Summary 讀取正式 Gate 與當次實際證據，呈現 Binary Identity、跨平台差異及 Installed Smoke；不自行創造成功、不顯示已移除階段，不新增獨立 Summary Artifact、平行驗收框架或永久 Test Registry。

## 6. Lean 正式驗證

L01 Ubuntu Preflight 使用固定工具鏈執行依賴準備、乾淨專案建置、公理與 Kernel 完整性檢查，細節依 [Lean 架構](../../formal-verification/architecture.md)。必要 Step 失敗須沿既有相鄰相依與 Confirm 傳遞，不增加 Job／Artifact 或平行 Gate，不取代既有 Python、Rust、Native、Host Simulation 與交付驗證。以實際受驗 SHA 的 Run／Attempt／Step／Log 驗收，Lean 統計與 Rust Identity／Count／Digest／Doc 分開。
