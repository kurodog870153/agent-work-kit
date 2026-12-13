# Agent Work Kit 的 AI 維護規範

本目錄集中管理本專案的 AI 維護規範，不參與 Runtime Skill 的安裝、規範載入及正式資料驗證。

## 1. 規範導覽

| 領域目錄 | 適用範圍 |
| --- | --- |
| [github/](github/) | GitHub Actions、Issue、需求討論及任務規劃；依 actions/、issues/ 子領域探索。 |
| [release/](release/) | 版本管理、發布、打包及安裝器。 |
| [cli/](cli/) | Rust Workspace 架構、crate 職責、公開契約、資料流及測試。 |
| [formal-verification/](formal-verification/) | Lean 業務與指示協議規格、規則變更範例、證明完整性、工具鏈與 CI／交付邊界，以及形式化與實作驗證的責任邊界及測試承接。 |
| [skills/](skills/) | Skill 架構、共用文件契約、規範載入及 Work／Tooling 責任邊界。 |

## 2. 規範載入

1. 進行專案相關工作前，依工作範圍選擇所有相關領域，遞迴探索其規範文件（含巢狀子目錄）；必要時擴大探索範圍。
2. 讀取候選規範的 YAML Frontmatter，以 `description` 作為適用性判斷依據，`metadata.tags` 作為輔助資訊。
3. 完整閱讀並遵守所有適用規範，不載入無關規範正文；適用性不明確時，進一步閱讀必要內容。
4. 工作範圍改變時，重新判斷適用規範。
5. 確認無適用規範時可繼續工作；適用規範無法讀取時，停止受影響的工作並回報。

## 3. 規範維護

1. 規範文件須遵循 [TEMPLATE.md](TEMPLATE.md) 定義的格式。
2. 新增或調整領域目錄及適用範圍時，須同步更新規範導覽表格。
3. 不維護個別規範文件索引，不新增規範載入程式或機制，使用執行環境既有的檔案探索及讀取能力。
