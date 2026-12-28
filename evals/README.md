# AI 行為評估資料集

`global/`、`skill/` 與 `work/` 依主要行為責任組織案例。每份問題集是 UTF-8 Pretty JSON 案例陣列，由 [JSON Schema Draft 2020-12](schema.json) 定義。評估按需在本地執行。

評估判定、AWBS、版本比較、資料集維護及正式摘要依 [AI 行為評估架構](../ai-maintainer-instructions/evals/architecture.md)。

實測結果見 [AI Work Evaluation Report](report.md)（英文正式摘要）。

## 案例格式

| 欄位 | 用途 |
| --- | --- |
| `id` | 穩定且可辨識的 kebab-case ID，整個資料集唯一。 |
| `input` | 按順序排列的一或多輪使用者輸入。每輪含 `content`，可加該輪的 `expected_output`。 |
| `expected_output` | 整體情境判定。與逐輪判定共用 `required`、`forbidden` 及可選的 `compliance`。 |
| `metadata` | `sources` 指向儲存庫相對路徑及章節，`preconditions` 記錄準備事項，可選的 `benchmark.dimension` 指定單一 Q01–Q08 維度。 |

`required` 與 `forbidden` 為可觀察行為的自然語言陣列，分別描述應發生及不得發生的事。具有 Benchmark 維度的案例須在整體或至少一輪提供實質通用判定。`compliance` 只補充適用的產品契約。僅評估產品契約的案例省略 `benchmark`，可直接用整體或逐輪的 `required`／`forbidden` 表達產品預期。

`preconditions` 依需要使用 `instructions`、`skills`、`workspace`、`records`、`authorization`、`session`、`tools` 或 `external_state`。每個採用的分類以非空文字陣列描述，省略未使用的分類。`session` 可記下須由評估者觀察的後續送出條件，並指出對應輪次。

## 本地準備與檢查

1. 以既有 Draft 2020-12 驗證器讀取 `schema.json`，先驗證 Schema 本身，再逐檔解析並驗證案例陣列。跨檔收集所有 ID 並檢查重複。核對來源路徑與章節是否存在且適用、判定是否為實質可觀察行為，以及前置與輸入是否相容。
2. 依前置在隔離 workspace 準備合成資料、可用工具及實際授權。正式 Work 紀錄用受測版本的 CLI 建立。原生 Baseline 可透過普通文件或其他原生機制達成等價業務狀態。初始前置無法建立時，記錄阻礙及 `NOT_RUN`。
3. 受測 AI 只取得當前輪次的使用者內容及正常可發現的環境與授權。來源、判定、評分欄位、評估者提示及答案留在評估端。等實際回覆、工具結果和狀態證明後續前置已成立才送出下一輪。保留已觀察的違規及未執行原因，讓評估者分別核對逐輪及整體證據。

4. 固定共用業務事實、使用者回答及授權策略，依前置和實際對話送出適用回覆。各組可用合法替代方式達成結果，合法完成即結束。跨 Session 案例須用真實新 Session 和正常持久化狀態，避免把答案或前次完整歷史注入新對話。記錄完整情境的實際輪次、用量及產品啟用證據。

## 測量工具

| 工具 | 用途 |
| --- | --- |
| [Promptfoo](tools/promptfoo/README.md) | 優先參考工具。從既有 JSON 批次產生設定、離線驗證並匯出結果。 |
