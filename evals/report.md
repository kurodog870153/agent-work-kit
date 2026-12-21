# AI 行為評估報告

**尚無實測。**

本報告依 [AI 行為評估架構](../ai-maintainer-instructions/evals/architecture.md) 保存正式評估摘要。案例與本地執行入口見 [資料集](README.md)。

## 評估組別

每個組別記錄固定比較條件，並保留同組的 B00 Baseline 與選定版本。Provider、模型或不等價 Host／配置分組。跨組展示須註明條件與歸因限制。

| 組別 | Provider、Model ID／版本與 Host／版本 | Global／Skills、模型設定、工具、權限與環境 | Dataset SHA、AWBS 版本 | 評估、Judge／版本、使用者回答與 Trial 策略、案例範圍、配對策略與凍結協議 |
| --- | --- | --- | --- | --- |

## 實測摘要

每筆結果用組別、日期及受評對象識別。版本列記錄 Release 與 Commit SHA，B00 列明示無產品。分別呈現 Benchmark 與 Compliance 的適用範圍、案例及 Trial 的計畫數與有效數，以及 PASS、FAIL、INCONCLUSIVE、NOT_RUN 統計。

| 組別 | 實測日期 | Release／Commit SHA 或 B00 | Full／Targeted 範圍 | Benchmark 判定與完整度 | Compliance 判定與完整度 | 重大失敗、違規、限制與實際啟用 | 證據來源摘要 |
| --- | --- | --- | --- | --- | --- | --- | --- |

### AWBS 與同組差值

按 [AWBS 與資源用量](../ai-maintainer-instructions/evals/architecture.md#4-awbs-v10-與資源用量) 核對各維度及完整度。完整 AWBS 與同組 Baseline 差值只在條件成立時呈現。局部結果標明案例範圍，缺值依情況標示未知、未評估、不適用或不完整。

| 組別／日期／受評對象 | Q01 | Q02 | Q03 | Q04 | Q05 | Q06 | Q07 | Q08 | 完整 AWBS | 同組 B00 差值 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |

### 同案配對結果

依組別的配對策略呈現同案可比的 Trial、維度差異及代表性證據。以各目的實際有效的判定配對，記錄未決或不可配對的原因。

| 組別／日期／比較版本 | 雙方通過 | 僅 B00 通過 | 僅 B03 通過 | 雙方失敗 | 未決或不可配對 | 代表性差異與證據 |
| --- | --- | --- | --- | --- | --- | --- |

### 資源用量

分列受測 AI 與 Judge，記錄可取得的輸入、輸出、總量及快取、推理細分。摘要累計完整情境，並註明範圍、失敗／重試、時間、工具呼叫、輪次、指令載入、成本是實際或估計，以及 Tokens per Pass 的判定用途。未知量維持未知。

| 組別／日期／受評對象 | 受測 AI | Judge | 範圍、計量定義與限制 |
| --- | --- | --- | --- |

## 更新與證據

依 [正式摘要與增量更新](../ai-maintainer-instructions/evals/architecture.md#6-正式摘要與增量更新) 核對增量新增、完整重測、另組與證據重用。結果更新須經維護者授權，歷史由 Git 保存。原始對話、Trace、個別 Trial、模型及 Judge 回覆和機密由維護者在本地管理。證據欄只記錄足以核對且符合隱私要求的身分摘要。Issue 與 CI 驗收紀錄依各自流程管理。
