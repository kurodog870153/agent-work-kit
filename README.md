# Agent Work Kit

Agent Work Kit（`agent-work-kit`）提供 Work 與 Tooling 兩個 Skill，協助你釐清需求、規劃與執行工作、保存驗收結果，並選擇適用的工具規範。

## 1. 功能

1. **Work：需求釐清**：需要正式討論紀錄時，釐清必要需求，保留原始 Requests、Current State、問答及決策證據，之後可從同一份 Discussion 繼續。
2. **Work：任務規劃**：Host 依需求關聯至少一份實際 Discussion；規劃完整交付規格、相依及必要 Criteria。
3. **Work：任務執行與驗收**：保存 Execution、Attempt、結果與證據，分別記錄 TASK 與需求兩層驗收；必要驗收全部通過才能完成 TASK。
4. **Work：需求修訂**：調整既有需求影響的 TASK 或建立獨立新 TASK，受影響的驗收須重新確認，既有歷史與未受影響的結果保留。
5. **Tooling：工具規範**：依實際操作選擇並驗證適用的工具政策；由 Host 提供、授權與執行工具。

正常業務的正式資料只透過 Work CLI 讀寫，以 Discussion、TASK、Execution、Task Acceptance、Requirement Acceptance 與 Correction 記錄保存；已發布的歷史不可覆寫，錯誤以 Correction 或合法修訂處理。授權的離線資料修復另見第 4 節。外部檔案由 Host 管理，必要資訊透過 Discussion 保存。Skill CLI 負責依需要載入 Skill 的指令。

## 2. 安裝

1. [macOS ARM64 安裝腳本](https://github.com/kurodog870153/agent-work-kit/releases/latest/download/install-agent-work-kit-from-github-release.command)
2. [Windows x64 安裝腳本](https://github.com/kurodog870153/agent-work-kit/releases/latest/download/install-agent-work-kit-from-github-release.bat)

安裝時可設定 AI 回覆與 Work 新撰自然語言紀錄的語言偏好。安裝步驟與選項請參閱 [Release 安裝指引](docs/release/README.md)。

## 3. 使用方式

在專案中開啟 Codex 或 Claude Code，直接描述想完成的工作。Codex 使用 `$work`，Claude Code 使用 `/work`。Host 依各功能的適用性與正式紀錄價值推薦；啟用 Work 不代表每個工作都要建立 Discussion 或 TASK，也不授予操作權限。

以下為使用情境，並非固定模式或必經流程：

1. **一般工作**：例如 `$work 修正設定頁的明確拼字錯誤`。不需要正式紀錄時，依既有授權直接處理、驗證及回報，不必先建立 TASK。
2. **正式討論**：例如 `$work 討論並記錄快取失效策略的需求與決策`。需要正式歷史時保存 Discussion；必要釐清一次問一題，明確需求不強制問答。之後可從同一份 Discussion 恢復，不必立即建立 TASK。
3. **正式任務規劃**：例如 `$work 根據已確認需求規劃聯絡表單的交付成果及驗收條件`。需要正式規格時，保存、審查並明確批准由內容摘要識別的實際候選，取得發布授權後才發布 TASK。原樣重存可沿用仍有效的批准。
4. **正式任務執行與續作**：指定已批准的正式 TASK 並授權執行。Host 按需選取 Execute，依實際規格、前置成果及驗收條件工作，在適用階段結束、安全暫停或回報前保存並確認實際成果及證據。

目前適用且有實質價值的多項功能可以同次推薦，由使用者獨立選擇。候選批准與發布、執行授權也可以在審查實際候選後同次明確給予，但各自獨立，未授權的操作不執行；既有有效授權不必重複取得。正式 TASK 的必要驗收及完成條件不因互動簡化而改變。

Host AI 會透過安裝入口與內建契約探索所需操作；使用者只需描述目標與授權範圍。CLI 的契約與探索設計見 [CLI 架構](ai-maintainer-instructions/cli/architecture.md#4-公開契約與資料流)，Host 的使用責任見 [Skill 架構](ai-maintainer-instructions/skills/architecture.md#35-cli-契約)。

Tooling 是獨立的 Skill，不依賴 Work 或 Global Instructions，可以單獨使用；Work 的操作需要工具規範時，Host 依原生 Skill Discovery 與使用者有效決定，按需獨立啟用 Tooling。載入 Tooling 不代表授權執行工具。

Work 的 Task 按需組合適用技術規範，將必要限制、決策及驗收標準保存至正式 TASK；Execute 以正式 TASK 為依據自主執行、驗證與記錄，不重新載入 Task 技術指令。Work／Skill CLI 保持正式資料與指令來源的既有責任邊界。

## 4. 正式紀錄離線修復

離線修復須另外授權、完整備份原始資料並隔離所有寫入，只在副本上驗證及處理。修復必須保留原始需求、確認、歷史及證據；無法確認資料語意或一致性時，保留備份並停止受影響的修復。

修復能力與資料完整性限制見 [CLI 架構](ai-maintainer-instructions/cli/architecture.md#4-公開契約與資料流)，Host 審查與替換責任見 [Skill 架構](ai-maintainer-instructions/skills/architecture.md#4-work-skill)。

## 5. 進一步閱讀

1. [AI 維護規範入口](ai-maintainer-instructions/README.md)。
2. [Skill 架構](ai-maintainer-instructions/skills/architecture.md)。
3. [CLI 架構](ai-maintainer-instructions/cli/architecture.md)。
4. [安裝器架構](ai-maintainer-instructions/release/installer-architecture.md)。
5. [AI 行為評估資料集與本地使用說明](evals/README.md)。

## 6. 授權

本專案自有資源採用 [MIT License](LICENSE)，允許個人及商業使用、修改與散布，詳細條款以 LICENSE 為準。第三方依賴及資源仍適用各自的授權條款；使用者自行產生的工作紀錄及業務程式碼不因使用本工具而適用本專案的 MIT 授權。

