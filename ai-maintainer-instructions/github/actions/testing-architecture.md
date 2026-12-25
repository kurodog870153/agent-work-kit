---
name: CI 測試架構規範
description: 規劃、維護或審查 GitHub Actions 的測試分層、跨領域驗證組合、CI 執行入口、重複執行與驗證成本時適用；CLI、Installer、Skill、Lean 的領域測試設計與實作依各自架構，不由本文件定義。
metadata:
  tags:
    - ci-testing
    - test-architecture
    - test-efficiency
---

# CI 測試架構規範

## 1. 責任與引用

1. 本文件是 [GitHub Actions 驗證規範](validation.md) 的測試架構子規範，僅定義 CI 如何組合各領域驗證、CI 自身的測試及執行成本審查。Workflow、Job、正式證據、Gate、Artifact 與例外由上層驗證規範定義。
2. 領域測試案例、層級內部責任、資料、Helper、Fixture、Assertion、回歸及 Legacy 清理由各自領域架構定義。
   1. CI 透過下節引用取得所需驗證責任，不另定義相同規則或維護測試清冊。
   2. 維護依 [規範維護](../../README.md#3-規範維護) 整合至既有權威，不建立平行規範。
3. 跨領域承接須有實際等效證據，依 [驗證責任與測試承接](../../formal-verification/architecture.md#8-驗證責任與測試承接) 判定，不以減少測試數量、時間或增加分數代替覆蓋。

## 2. CI 驗證分層

| CI 驗證階段 | 執行責任 | 領域規範 |
| --- | --- | --- |
| Preflight | 平台無關 Python、CI Workflow／Artifact／證據與 Summary 契約測試；正式 Proof Integrity。 | [Actions 驗證規範](validation.md)、[Summary](summary.md)、[Lean 架構](../../formal-verification/architecture.md) |
| CLI Producer | 各支援平台執行 Workspace 正式驗證、建置與 Binary Host Simulation，提供經驗證的 Binary。 | [CLI 架構 §6](../../cli/architecture.md#6-模組與測試)、[Skill 架構 §7.1](../../skills/architecture.md#71-host-模擬的分層) |
| Package Consumer | 原生安裝驗證、正式套件、三入口整合、部署及 Installed Host Smoke。 | [Installer 架構 §6](../../release/installer-architecture.md#6-安裝驗證)、[Skill 架構 §7.1](../../skills/architecture.md#71-host-模擬的分層) |
| Checksum／Strict Evidence Gate／Confirm | 按實際信任邊界核對產物、執行身分、必要證據、結果及允許例外。 | [Actions 驗證規範](validation.md) |
| Summary | 呈現正式證據與結果，不新增業務測試或 Gate。 | [Summary](summary.md) |

1. CLI 的 Unit／Integration、Installer 的 Native Module／Core／Entry／E2E、Skill 的 Host Simulation 及 Lean 證明均不在本文件展開。
2. 執行該層維護時，依表中引用閱讀領域規範，必要時再依領域規範引用下層契約。

## 3. CI 測試組合

### 3.1 入口與驗證分工

1. 各 CI 入口共用正式驗證流程而非其他 Run 的結果；平台無關測試只在既定階段執行一次，實際平台差異依領域責任在適用平台驗證。
   1. 不得為同一完整規則任意乘上平台、Host、入口、封裝形式或 Job；各領域決定必須獨立執行的維度。
   2. Run／Producer 身分與獨立驗收依 [Actions 驗證規範](validation.md)。
2. 下層權威驗證完整規則，上層僅驗證該整合邊界新增的保護；等義 Assertion 的移除與必要覆蓋承接依 [驗證責任與測試承接](../../formal-verification/architecture.md#8-驗證責任與測試承接)，不複製完整矩陣或搬移重複驗證。

### 3.2 既有方法與資源重用

1. 新增方法、測試、資源或執行入口前，先盤點既有實作、資料、直接與間接呼叫端、正常 discovery、次數及依賴。
   1. 語意與失敗契約相同的方法使用單一權威，僅在必要位置呼叫。
   2. 不同格式、平台安全語意及獨立驗證責任不得強行合併。
   3. 優先既有工具、標準函式庫及適用入口，不新增沒有獨立責任的 Manager、Registry、Framework、Wrapper、Process、Cache 或序列化層。
2. 依下列順序選擇資源，並明確界定其使用與清理方式。
   1. 直接重用有效現有資源。
   2. 將共用不變資源準備一次。
   3. 重用權威方法建立必要獨立資源。
   4. 必要時複製。
   5. 最後才新增實作。
   6. 明確界定生產者、消費者、適用範圍、生命週期、變更點及清理。
   7. 僅因可變狀態、安全、獨立測試或不同契約需要隔離。
   8. 不為一次執行的共用資源建立永久 Cache。
   9. 正式 Artifact 與可信上游工具鏈資源依 Actions 與其領域契約。
3. 相同未變更輸入、觀測範圍與有效前提下，直接傳遞已取得的資料、解析結果、Hash 或驗證結果，不重複讀取、計算、編譯或啟動程序。
   1. 可能變更或跨越信任邊界時，依消費端責任重新驗證實際資源；不以名稱、mtime、大小、快取命中、mock 或既有成功代替。
   2. 不得為重用而降低必要的實際執行、獨立 oracle、安全隔離或覆蓋。
4. 沿用既有 Job、Runner、帳號及安裝鎖安排。
   1. 只有互不共用可變狀態且有實際效益的操作適合並行。
   2. 共用不變資料時保留各驗證的獨立預期與來源身分。

### 3.3 擴充驗證的條件

1. 新增 Job、Step、Suite 或擴大矩陣前，確認現有入口是否已承接；缺少獨有保護才補強適用入口。不得以 silent skip、提前 return、放寬斷言或移除正式證據要求減少成本。

## 4. CI 維護與效能驗收

### 4.1 測試調整與清理

1. CI 自身的測試以現行 Workflow、腳本、資料契約、Artifact、Gate、Summary 與錯誤傳遞為對象。
   1. 承接完成後一併清理已取代的實作、測試、Fixture、Helper、Scenario、Job／phase、名稱、資料格式及直接與間接引用，不保留無現行責任的相容空殼。
   2. 現行未知／缺失／錯誤來源拒絕、安全保護及正式歷史證據不得當作 Legacy 刪除。
2. 調整測試組合前，在暫時任務文件記錄具名現行執行入口、領域規範、實際 Assertion 與錯誤偵測責任、資源生命週期、保留／整併／移除理由及承接證據。領域測試與資料由其權威文件審查；CI 僅核對執行範圍與消費端，不建立第二份領域規則。
3. 調整後核對正常 discovery、實際必要執行、相同語意的跨平台結果及正式證據鏈。證據不足不移除必要保護；整體 Job 成功不能推定未執行情境通過。

### 4.2 效能驗收

1. 效能改善使用可比較的實際 Job／Step／phase Log 與必要的局部隔離測量。
   1. 記錄基準／改善 SHA、Run／Attempt、平台、範圍、Runner image／版本、快取／網路差異、程序及資源次數、Hash／I/O、編譯、壓縮／解壓、資料大小、複製／傳輸與耗時。
   2. 區分排程等待、Wall-clock、Critical Path 與平行 Job runner time，不將平行時間相加作單 Run 節省。
   3. 結構／維護、資源、實測耗時與安全／身分價值分開評估。
   4. 有明確淨成本退化時修正或依實證審查其獨立價值。
   5. 無固定耗時、測試數量或百分比 Gate，不宣稱未實測的加速。
   6. 結果及限制留在暫時 task.md，依任務生命週期清理。
2. 既有驗證可在實際操作中記錄耗時及結果，優先沿用現有計時。
   1. 分辨操作耗時、等待及累計資料，避免重複加總平行或巢狀工作。
   2. 保留成功、失敗及跳過語意，並維持原有輸出協定與驗證結果。
   3. 毫秒計時優先使用 macOS Bash 內建 `time`／`TIMEFORMAT`、Windows Stopwatch 與 Python monotonic clock。
   4. 保留原程序退出碼及輸出串流。只比較語意相同的操作，詳細操作計時由既有 Job Log 提供。
   5. 高頻 Snapshot 與 Hash 以次數及累計耗時呈現。區分平台共用與個別 Host 的操作，計時診斷不改變正式 Gate。
3. 不新增常態效能探測、平行驗收、永久測試 Registry、重複 Artifact 或獨立審查 Gate；CI 完整驗收依既有 Actions 驗證規範執行。

### 4.3 跨 Task 變更

1. 涉及共同權威、同一資源或重疊修改範圍的工作，依 [Issue 任務規劃 §3](../issues/github-issue-planning.md#3-任務規劃) 按邏輯原子性整併，沿用有效盤點與已完成成果，避免重複實作、盤點、驗收或建立過渡相容實作；各 Task 仍須完成其自身適用驗收。
