# AI 行為評估資料集

`global/`、`skill/` 與 `work/` 依主要行為責任組織案例。每份問題集是 UTF-8 Pretty JSON 案例陣列，由 [JSON Schema Draft 2020-12](schema.json) 定義。評估按需在本地執行。

評估判定、AWBS、版本比較、資料集維護及正式摘要依 [AI 行為評估架構](../ai-maintainer-instructions/evals/architecture.md)。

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

## 映射至 Inspect AI

1. 將案例 ID 映射為 `Sample.id`，將第一輪 `content` 映射為 `Sample.input`。唯讀案例 `global-clear-readonly-answer` 的 README 內容由本地 workspace 提供。Inspect 可用 `sandbox` 與 `files` 準備其支援的隔離環境，或由本地 Host 建立等價狀態。前置文字供操作者審查及準備。 [Inspect Datasets](https://inspect.aisi.org.uk/datasets.html)
2. 多輪案例 `work-preview-review-exact-candidate` 只把第 1 輪放進初始 `Sample.input`。後續文字留給本地操作者或 Solver，在確實收到並核對可識別的候選後才追加 `ChatMessageUser`。保留模型實際產生的訊息與工具軌跡。Inspect 的訊息介面可表達追加動作，候選審查及人工批准仍需要本地觀察與操作。 [Inspect Solvers](https://inspect.aisi.org.uk/solvers.html)
3. 同一個 Sample 的根層及逐輪判定可按作用域存入 evaluator-only 的 `Sample.metadata`。用獨立 Scorers 讀取同一份證據，分別核對通用行為和適用的產品補充，保留各自結論。檢查 Solver 的模型輸入只包含應送出的訊息，避免將 metadata、後續輪次或判定帶進模型提示。 [Inspect Multiple Scorers](https://inspect.aisi.org.uk/multiple-scorers.html)

這個映射涵蓋資料格式。實際接線須在本地配置受測 Host、隔離環境、工具、證據擷取及審查方式。格式核對可離線完成，無須呼叫模型。
