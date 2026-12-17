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
2. 領域測試案例、層級內部責任、資料、Helper、Fixture、Assertion、回歸及 Legacy 清理由各自領域架構定義。CI 透過下節引用取得所需驗證責任，不另定義相同規則或維護測試清冊。
3. 跨領域承接須有實際等效證據，依 [驗證責任與測試承接](../../formal-verification/architecture.md#8-驗證責任與測試承接) 判定，不以減少測試數量、時間或增加分數代替覆蓋。

## 2. CI 驗證分層

| CI 驗證階段 | 執行責任 | 領域規範 |
| --- | --- | --- |
| Preflight | 平台無關 Python、CI Workflow／Artifact／證據與 Summary 契約測試；正式 Proof Integrity。 | [Actions 驗證規範](validation.md)、[Summary](summary.md)、[Lean 架構](../../formal-verification/architecture.md) |
| CLI Producer | 各支援平台執行 Workspace 正式驗證、建置與 Binary Host Simulation，提供經驗證的 Binary。 | [CLI 架構 §6](../../cli/architecture.md#6-模組與測試)、[Skill 架構 §7.1](../../skills/architecture.md#71-host-模擬的分層) |
| Package Consumer | 原生安裝驗證、正式套件、三入口整合、部署及 Installed Host Smoke。 | [Installer 架構 §6](../../release/installer-architecture.md#6-安裝驗證)、[Skill 架構 §7.1](../../skills/architecture.md#71-host-模擬的分層) |
| Checksum／Strict Evidence Gate／Confirm | 按實際信任邊界核對產物、執行身分、必要證據、結果及允許例外。 | [Actions 驗證規範](validation.md) |
| Summary | 呈現正式證據與結果，不新增業務測試或 Gate。 | [Summary](summary.md) |

CLI 的 Unit／Integration、Installer 的 Native Module／Core／Entry／E2E、Skill 的 Host Simulation 及 Lean 證明均不在本文件展開；執行該層維護時，依表中引用閱讀領域規範，必要時再依領域規範引用下層契約。

## 3. CI 測試組合

1. 每個 CI 入口重用相同正式驗證流程，平台無關測試只在既定階段執行一次；實際平台差異依領域責任在適用平台驗證。不得為同一完整規則任意乘上平台、Host、入口、封裝形式或 Job；各領域決定必須獨立執行的維度。
2. 共用下層測試驗證完整規則，上層僅加入該整合邊界獨有的保護。不得將下層完整測試矩陣複製到上層或以另一 Job 重跑來替代覆蓋承接。各層仍需驗證自己新增的風險。
3. 重用正式 Producer、符合前置條件且未變更的輸入與中間產物；不得以未驗證或身分不明的結果、其他 Run 的產物、快取命中或 mock 代替必要實證。不同信任邊界的獨立驗證及實際執行要求依 Actions 驗證規範與所屬領域保留。
4. 新增 Job、Step、Suite 或擴大矩陣前，先核對現有正常 discovery、執行入口、被呼叫次數與依賴。若已在適用層執行，不重複加入 CI；若缺少獨有保護，優先補入原有適用入口。不得以 silent skip、提前 return、放寬斷言或移除正式證據要求減少成本。

## 4. CI 維護與效能驗收

1. CI 自身的測試以現行 Workflow、腳本、資料契約、Artifact、Gate、Summary 與錯誤傳遞為對象。已退役的 Job、phase、名稱、資料格式及消費端不保留無現行責任的測試或相容空殼；必要未知／缺失／錯誤來源拒絕按現行契約驗證。
2. 調整測試組合前，在暫時任務文件記錄具名現行執行入口、領域規範與錯誤偵測責任、保留／整併／移除理由及承接證據。領域 Assertion、Helper、Fixture、回歸與 Legacy 清理由其權威文件審查；CI 僅核對執行範圍與消費端，不建立第二份領域規則。
3. 調整後核對正常 discovery、實際必要執行、相同語意的跨平台結果及正式證據鏈。證據不足不移除必要保護；整體 Job 成功不能推定未執行情境通過。
4. 效能改善使用可比較的實際 Job／Step／phase Log、必要時局部隔離調查及程序次數；記錄基準／改善 SHA、Run／Attempt、平台、範圍、耗時、Runner／快取／網路差異與 Critical Path。不將平行 Job 的時間相加作整體節省，不以固定耗時／測試數量作 Gate，不宣稱未實測的加速。結果留在暫時 task.md，依任務生命週期清理。
5. 不新增常態效能探測、平行驗收、永久測試 Registry、重複 Artifact 或獨立審查 Gate；CI 完整驗收依既有 Actions 驗證規範執行。
