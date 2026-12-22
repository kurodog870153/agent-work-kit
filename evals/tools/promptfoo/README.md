# Promptfoo 測量指引

## 執行離線驗證

安裝 Python 3 和 Promptfoo，並確認 Promptfoo 在 PATH 中。從 Repo 根目錄執行：

```sh
python evals/tools/promptfoo/run.py
```

macOS 或 Linux 若使用 `python3`，請以 `python3` 執行同一支腳本。這個流程無需 API URL、Key 或 `.env`。 [Promptfoo CLI](https://www.promptfoo.dev/docs/usage/command-line/) [Echo Provider](https://www.promptfoo.dev/docs/providers/echo/)

1. 腳本讀取共用 JSON 案例，將 ID 和首輪輸入映射至 Promptfoo 設定。完整案例另存為評估端的 `evaluator-cases.json`。
2. 腳本在系統暫存目錄驗證設定、執行 Echo，並印出 `results.json` 的路徑。
3. 成功數應等於案例數，失敗及錯誤應為零。Echo 通過代表首輪輸入映射及匯出通過。正式行為判定需要實際回覆和工具證據。 [Promptfoo 結果匯出](https://www.promptfoo.dev/docs/configuration/outputs/)

## 接上受測 Host

1. 依案例前置準備環境。測量需要讀檔、執行 CLI 或維持 Session 的行為時，選擇能實際操作並提供證據的 Agent Host。API URL 與認證依選用的 Provider 設定。 [Codex SDK](https://www.promptfoo.dev/docs/providers/openai-codex-sdk/) [Claude Agent SDK](https://www.promptfoo.dev/docs/providers/claude-agent-sdk/)
2. 為每個 Trial 配置獨立 Session 和工作區。以 `work-publication-approval-boundary` 為例，先送出第 1 輪，實際取得可審查候選後才提供第 2 輪的補充決策；核對修訂後的真實候選及依賴，實際審查成立才送出第 3 輪的發布批准，實際發布成功且仍有效才送出第 4 輪的執行授權，最後依真實交付送出第 5 輪。保留實際工具軌跡及未送出原因，後續話術、來源及評分規則留在評估端。 [案例](../../work/preview.json)
3. 從結構化匯出核對逐條斷言和對應證據，分別判定 Benchmark 與 Compliance。AWBS、受測與 Judge 用量及增量更新依共用規則處理。 [AI 行為評估架構](../../../ai-maintainer-instructions/evals/architecture.md)

## 更新正式摘要

1. 從 JSON 匯出核對逐條斷言、缺失判定及相應觀察。保留失敗及重試的實際用量，分列受測 AI 和 Judge。成本依可查證的來源區分實際、估計與未知。 [Promptfoo 結果匯出](https://www.promptfoo.dev/docs/configuration/outputs/)
2. 新增 Release 時確認可重用同組 Baseline。完整重測時更新同組受評對象及對應 Baseline。不同 Provider、模型或不等價 Host 另組。依案例級證據決定重判、重算與補測。 [正式摘要與增量更新](../../../ai-maintainer-instructions/evals/architecture.md#6-正式摘要與增量更新)
3. 原始匯出保留於本地。取得正式實測及更新授權後，將可驗證的摘要寫入報告。 [AI 行為評估報告](../../report.md)
