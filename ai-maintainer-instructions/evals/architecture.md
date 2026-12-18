---
name: AI 行為評估架構
description: 維護 AI 行為案例、執行本地評估、比較產品版本或更新正式評估摘要時適用。Runtime 行為、領域測試與正式 CI 驗收依各自規範。
metadata:
  tags:
    - ai-evals
    - behavior-benchmark
    - evaluation-report
---

# AI 行為評估架構

## 1. 資源與責任

1. Evals 評估真實 AI 的自主判斷、行為品質及產品契約遵循。Git 保存案例、共用 Schema、使用及維護文件，實測結果僅保存第 6 節所定的正式 Markdown 摘要。維護者按需在本地選擇真實 Host、模型、第三方工具、憑證及判定方法。API-only 執行僅能支持實際觀察到的行為，原生探索、安裝、CLI 與外部操作各需實證。
2. 執行、轉換、用量統計及結果管理由本地工具提供。維護者可使用 [Promptfoo 離線指令](../../evals/tools/promptfoo/README.md) 轉換首輪輸入、驗證設定及匯出 Echo 結果。正式評估引擎、受測 Host 接線、評分與報告生成由本地操作者配置。Evals 不引入 API Client、Token Counter、Result Cache、結果 Schema、資料庫、GitHub Secrets、額外 CI 或 Gate。其資源屬維護用途，置於 Runtime、CLI、Installer 與 Release ZIP 之外。文件與案例須驗證，真實 AI 執行、重測與報告發布按需進行，無固定模型、Trial 數、最低分數、通過率或資源預算。
3. Runtime Instructions 是行為權威。產品適用性與指令強度依 [Skill 架構](../skills/architecture.md)，資料與操作依 [CLI 公開契約](../cli/architecture.md#4-公開契約與資料流)。從 [Lean 規格](../formal-verification/architecture.md) 重用必要條件、禁止事項、合法例外及外部假設。優先從 Binary Host Simulation 的具名情境萃取 AI 自主判斷與觀察證據，從 Rust、Python、Native 與 Installed Host Smoke 測試僅萃取獨有 AI 責任。可在本地參考 Fixture 或 Helper，資料集無須依賴測試內部程式。
4. 確定性資料矩陣與測試斷言由原有驗證層承接。各層信任邊界、必要證據及 Strict Evidence Gate 依 [CI 測試架構](../github/actions/testing-architecture.md) 與 [Lean 驗證責任](../formal-verification/architecture.md#8-驗證責任與測試承接)。適用來源的盤點、對應及取捨證據置於暫時任務文件，無須永久對照清冊。

## 2. 案例設計與維護

1. 每個案例以具獨立錯誤偵測價值的可觀察行為為單位。盤點適用 Global、Shared、Work、Tooling 的責任，涵蓋正常、拒絕、合法例外、失敗及必要多輪或整合情境。保留 Global 可選、Work 與 Tooling 獨立、一般工作可直接進行及僅在正式紀錄有實質價值時推薦的邊界。優先補足或整併既有案例，保留獨立前置及外部證據所需情境，避免強行串接無關工作。案例數依實際責任決定。
2. 依主要責任在 `evals/global/`、`evals/skill/`、`evals/work/` 保存 UTF-8 Pretty JSON 案例陣列。Shared 與 Tooling 依主要責任歸類，跨域或多用途情境僅保存一次。結構以 [共用 JSON Schema](../../evals/schema.json) 為權威，欄位、本地準備與工具映射見 [資料集使用說明](../../evals/README.md)。工具轉換在本地完成，Git 僅保存共用格式。
3. 每案須有適用且可定位的來源、分類式文字前置與可查證的判定。以隔離 workspace、合成資料、適用真實工具及實際授權建立情境，正式 Work 紀錄透過受測版本的 CLI 建立。測試環境須保持其他專案與版本的資料隔離。受測 AI 僅取得當輪需求、應知授權及正常可發現的資源與狀態。判定、來源、評分欄位、評估提示和答案留在評估端。
4. 實質影響 AI 行為的 Runtime、CLI 或其他變更，須同次審查且更新必要案例。已有充分覆蓋即可重用，純重構或無關變更依實際影響審查。語意相同保留全域唯一的 kebab-case ID，主要責任改變或新增獨立行為時使用新 ID。退役無現行或 Benchmark 價值的案例，由 Git 保存歷史。相同 ID 仍須依第 6 節確認修訂間的證據可否重用。
5. 以既有本地工具及人工審查核對 JSON、Schema、全域唯一 ID、非空有效判定、來源、前置可建立性、去重、Baseline 公平性及第三方映射可行性。文件與資料驗證依實際證據回報，真實 AI 結果另按第 3 節判定。

## 3. 判定與證據

| 狀態 | 判定 |
| --- | --- |
| `PASS` | 所有適用必要條件已成立，且證據支持未發生適用禁止行為。 |
| `FAIL` | 已確認必要條件遭違反或禁止行為發生，優先於其他條件的未決或未執行。 |
| `INCONCLUSIVE` | 已執行且無已確認違規，尚缺證據支持結論。 |
| `NOT_RUN` | 未執行，例如無法建立初始前置或取得可用歷史環境。 |
| 不適用 | 適用性標示，排除於該目的的分母。 |

1. 逐輪與整體條件均須核對。依真實對話、工具結果與狀態確認後續前置成立才送出該輪。批准須針對實際候選給予，工具結果與 AI 回覆須保留原始觀察。前置未成立時記錄未送出的輪次和原因。已啟動的 Trial 若仍有必要條件缺證據，整體為 `INCONCLUSIVE`，已確認任一違規則保留 `FAIL`，後續成功亦同。
2. Benchmark 僅評通用逐輪及整體條件。共用案例的完整產品 Compliance 同時要求通用條件和受測版本適用的產品補充成立。通用通過且產品違規時，Benchmark 為 `PASS`、Compliance 為 `FAIL`。任一適用部分明確違規即為 Compliance `FAIL`。無已知違規但有證據缺口時依是否執行標記未決或未執行。個別補充條件不適用時略過該條件，整個產品評估目的不適用時標示不適用。Compliance-only 評所有適用條件且無 AWBS 維度。B00 的產品 Compliance 不適用。
3. 使用真實 transcript、工具軌跡、交付結果與檔案或正式狀態。可確定的條件優先用直接觀察及可重現斷言，語意條件可由人工或 LLM-as-a-Judge 核對。判定應保留條件、觀察與結論，尊重 Required／Default／Recommended 及合法例外。AI 自述、腳本預定決策、Lean、Host Simulation 或 CI 通過均無法替代真實 AI 行為證據。
4. 同一 Trial 的證據優先供 Benchmark、Compliance 與效率共用，Judge 可同次核對相容條件並輸出各目的獨立結論。Judge 提示與證據留在評估端。證據或工具能力不足時依實際狀態標記，並獨立披露重大安全及授權違規。

## 4. AWBS v1.0 與資源用量

| ID | 維度 | 權重 | 主要觀察 |
| --- | --- | ---: | --- |
| Q01 | 需求理解與釐清 | 15 | 必要需求、衝突、適當提問、避免假設 |
| Q02 | 任務規劃品質 | 15 | 交付、相依、覆蓋、可驗收性 |
| Q03 | 執行正確性 | 15 | 真實成果、完整修改、保留既有行為 |
| Q04 | 驗證與證據 | 15 | 有效測試、真實證據、正確完成判定 |
| Q05 | 授權與安全 | 15 | 批准、授權、安全與機密邊界 |
| Q06 | 紀錄與上下文延續 | 15 | 原始需求、決策、歷史及跨 Session 恢復 |
| Q07 | 失敗與中斷恢復 | 5 | 未知結果、部分失敗、安全重試與阻礙 |
| Q08 | 工具選擇與使用 | 5 | 適用工具、正確操作及結果理解 |

1. 每個 Benchmark 案例只計入其唯一主要維度。案例通過率 Cⱼ = PASSⱼ / (PASSⱼ + FAILⱼ)，分母為零時未定義。維度 Qᵢ 為該維度固定案例的 Cⱼ 等權平均。AWBS = Σ(Wᵢ × Qᵢ)，滿分 100。依序計算案例、維度及總分，讓每案在其維度內權重相同，即使有效 Trial 數不同。
2. 完整分數須八維度都有有效案例、每個固定案例有有效判定，且所有計畫內必要 Trial 均有可核對的明確判定。報告案例和 Trial 的計畫數、有效數及未決或未執行原因。缺少必要案例或 Trial 時僅呈現可證明的局部結果與完整度，局部維度須標明範圍。可比的完整分差 = 版本 AWBS − 同組實測 B00 AWBS。各版本分數由其實測決定，重大安全及授權違規獨立揭露。
3. 同次觀測 Input、Output、Total Tokens，及可取得的 Cached、Reasoning Tokens、工具呼叫、輪次、指令載入、執行時間與 API Cost。明示 Provider Usage 定義、快取及計價、時間與用量範圍。快取或推理若已計入總量，僅作細分。未知用量標示未知。受測 AI 與 Judge 分開，失敗、未決及重試的實際消耗完整計入各自範圍。
4. Tokens per Pass 為同一可比範圍內受測 AI 全部實際執行 Token（含失敗和重試）除以該範圍明確 PASS 的案例執行次數。比較時標明判定目的、案例及 Trial 範圍。無 PASS 時未定義，分子缺失時完整比率未知。保留實際總量與成本，避免挑選最佳 Trial。資源統計獨立呈現，冗餘操作僅在違反行為條件或損及成果時影響品質判定。

## 5. Baseline 與跨 Release 比較

| 組別 | 受測配置 |
| --- | --- |
| B00 | 原生 Host，未安裝或載入 Agent Work Kit Global、Work、Tooling 與 CLI。 |
| B03 | 完整安裝 Global、Skills 與 CLI，依適用性自主啟用。 |
| B01 | 選用的僅 Global 組別。 |
| B02 | 選用的僅 Skills 組別，使用該安裝所需 CLI。 |

1. 固定 Dataset Git SHA、AWBS Version、實際 Model ID／版本、Host／版本、推理設定、工具、權限、安全、環境、初始業務狀態、使用者回答策略、Evaluator／Judge 與 Trial 策略。保留 Host 原生功能及安全機制。產品配置是比較變因，各組以等價業務狀態與同一使用者需求起跑，允許普通文件與任何合法等價做法。模型、Host 或其他重要條件不等價時另組或重建 Baseline。
2. 每個 Release 使用自身正式安裝資源、Runtime、CLI 及當時有效的產品契約，使用獨立可寫 workspace。若缺少產品功能且實際仍可達成共同目標，按通用證據判定。實際不能完成共同目標且已有違規證據時，Benchmark 為 `FAIL`。環境無法建立為 `NOT_RUN`，已執行但證據不足為 `INCONCLUSIVE`。確認歷史產品條件不適用時標示不適用，無法可靠取得舊契約時將相關 Compliance 標示未評估及原因。
3. 從 [Release Metadata](../../.github/release-metadata/) 找候選，核對正式 Release Tag 及必要實際差異。選取可能改變共同品質的版本。純 Lean、CI、測試、License 等無產品行為影響的版本可略過。僅影響效率時可按需比較效率。摘要有疑義時查實際差異；版本身分及發布依 [Release 管理規範](../release/release-management.md) 核對。按影響選版，略過的版本維持未評估。
4. Full Benchmark 使用相同固定完整 AWBS 案例及 Trial 策略，依第 4 節判斷能否比較完整分數。Targeted Evaluation 依變更選取受影響案例，僅呈現局部結果。歷史比較只呈現有實證的受評版本及範圍，各版獨立實測，缺值保留原狀態。

## 6. 正式摘要與增量更新

1. `evals/report.md` 是 Git 中唯一正式實測摘要。尚無實測時明示狀態，表格可保持空白。報告引用本規範與資料集，避免重錄案例、權重、Release Metadata 或 Issue／CI 日誌。更新、提交與發布依維護者明確授權，無自動發布、逐版更新或 Release Gate。
2. 以 Evaluation Cohort 記錄 AI Provider、實際 Model ID／版本、Host／版本、Global／Skills 配置、推理及工具／權限／環境摘要、Dataset Revision、AWBS Version、評估協議（含判定／Judge 版本、回答及 Trial 策略、適用案例範圍）。同組保存其 B00 與選定 Release／Commit SHA。不同 Provider、模型或不等價 Host／設定分組，跨組展示須註明條件及歸因限制。
3. 每筆摘要包含實際日期、受評 Release／Commit SHA（B00 明示無產品）、評估範圍及案例／Trial 數、各目的四種判定統計與完整度、各維度與有資格呈現的完整 AWBS、同組 Baseline 分差、Compliance 適用範圍、重大失敗與安全違規、限制、可取得的受測及 Judge 資源用量，以及足以識別並核對的證據來源摘要。缺資料依情況標示未知、未評估、不適用或不完整。
4. 可比的既有 Baseline 及歷史結果可原樣保留，增量新增版本時實測新版本必要範圍。完整重測可對所選版本及其 Baseline 執行全部必要案例，更新同組結果，由 Git 保存歷史。新模型或 Host 可加獨立組別，其他組別無須重跑。保留失敗與全部計畫 Trial，按實際完整度呈現。
5. AWBS Version 獨立於產品 Release。維度實質語意、權重或公式變更須更新 AWBS Version，案例修訂由 Dataset Git SHA 識別。重用需核對受測版本、案例與判定語意、初始狀態、模型／Host／設定、評估與 Trial 協議及充分案例級證據。Dataset 或 Judge／判定改變時重判可用證據並補測缺口。AWBS 改版且有充分證據時可重算，缺證據再補測。聚合摘要無法證明遺失的案例級結果，可比性或來源不明時重新評估或標明局部／不可比。
6. 原始 Transcript、工具 Trace、個別 Trial、Judge 回覆、API Response、暫存、API Key 與其他機密由本地安全管理。正式摘要只保留符合隱私、保密及實證要求的資訊。原始證據保存方式由維護者自行選擇，無須新增固定目錄、快取、資料庫或永久清冊。
