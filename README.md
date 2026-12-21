# Agent Work Kit

Agent Work Kit（`agent-work-kit`）提供 Work 與 Tooling 兩個 Skill，協助你釐清需求、規劃與執行工作、保存驗收結果，並選擇適用的工具規範。

## 1. 功能

### 1.1 Work

1. 需要正式討論紀錄時，Work 協助釐清需求，並在 Discussion 保留原始 Requests、Current State、問答及決策證據，供後續接續。
2. 規劃任務時，Host 依需求關聯至少一份實際 Discussion，並定義完整的交付規格、相依與必要 Criteria。
3. 執行任務時，Work 保存 Execution、Attempt、結果與證據，並分別記錄 TASK 與需求的驗收結果。必要驗收全部通過後，才能完成 TASK。
4. 需求修訂時，調整受影響的 TASK 或建立獨立的新 TASK。重新確認受影響的驗收，並保留既有歷史與未受影響的結果。

### 1.2 Tooling

1. Tooling 依實際操作選擇並驗證適用的工具規範。工具由 Host 提供、授權與執行。

### 1.3 正式資料與指令載入

1. 正常業務的正式資料只透過 Work CLI 讀寫，以 Discussion、TASK、Execution、Task Acceptance、Requirement Acceptance 與 Correction 記錄保存。
2. 已發布的歷史不可覆寫，錯誤以 Correction 或合法修訂處理。授權的離線資料修復另見第 4 節。
3. 外部檔案由 Host 管理，必要資訊透過 Discussion 保存。
4. Skill CLI 負責依需要載入 Skill 的指令。

## 2. 安裝

1. [macOS ARM64 安裝腳本](https://github.com/kurodog870153/agent-work-kit/releases/latest/download/install-agent-work-kit-from-github-release.command)
2. [Windows x64 安裝腳本](https://github.com/kurodog870153/agent-work-kit/releases/latest/download/install-agent-work-kit-from-github-release.bat)
3. 安裝時可設定 AI 回覆與 Work 新撰自然語言紀錄的語言偏好。安裝步驟與選項請參閱 [Release 安裝指引](docs/release/README.md)。

## 3. 使用方式

### 3.1 第一次使用 Work

1. 安裝後，在要工作的專案目錄開啟 Codex 或 Claude Code，依你使用的工具輸入下列其中一個指令。
2. Codex　`$work 修正設定頁的拼字錯誤`
3. Claude Code　`/work 修正設定頁的拼字錯誤`
4. 把範例文字換成自己的目標即可。像拼字修正這類範圍明確的小事，AI 可在你授權的範圍內直接處理、驗證並回報。需要保留正式紀錄時，可以直接在指令中說明，也可以在 AI 提出建議時再選擇。

### 3.2 保存正式紀錄或續作

1. 要保存討論結果，可以請 AI「討論快取失效策略，並把需求與決策記到 Discussion」。之後可以從同一份 Discussion 繼續。
2. 要把討論轉成任務，可以請 AI「根據這份 Discussion 規劃聯絡表單的交付成果與驗收條件」。AI 會準備 TASK 候選供你審查。確認候選內容後，再明確批准該版本並授權發布。
3. 要執行或接續任務，請提供 TASK ID 並授權執行，例如「接續執行 TASK `<ID>`，完成後記錄驗收結果」。AI 會依正式規格與前置成果執行，並保存結果及驗收證據。必要驗收全部通過後，TASK 才能完成。
4. 候選批准、發布授權與執行授權各自獨立。在各項前置條件都滿足時，可以在同一則回覆中分別給予。詳細流程見 [Skill 架構的 Work 章節](ai-maintainer-instructions/skills/architecture.md#4-work-skill)。

### 3.3 單獨使用 Tooling

1. 只想確認某項操作適用的工具規範時，可以單獨啟用 Tooling。這也適用於未啟用 Global Instructions 的安裝。例如，請 AI 先確認透過 MCP 讀取專案檔案時應遵守哪些規範。
2. Codex　`$tooling 先確認透過 MCP 讀取這個專案檔案時適用的工具規範`
3. Claude Code　`/tooling 先確認透過 MCP 讀取這個專案檔案時適用的工具規範`
4. AI 會依操作目標與目前可用的工具選擇規範。實際操作仍須符合你在 Codex 或 Claude Code 中給予的授權。

## 4. 正式紀錄離線修復

1. 離線修復須另外授權、完整備份原始資料並隔離所有寫入，只在副本上驗證及處理。修復必須保留原始需求、確認、歷史及證據；無法確認資料語意或一致性時，保留備份並停止受影響的修復。
2. 修復能力與資料完整性限制見 [CLI 架構](ai-maintainer-instructions/cli/architecture.md#4-公開契約與資料流)，Host 審查與替換責任見 [Skill 架構](ai-maintainer-instructions/skills/architecture.md#4-work-skill)。

## 5. 進一步閱讀

1. [AI 維護規範入口](ai-maintainer-instructions/README.md)。
2. [Skill 架構](ai-maintainer-instructions/skills/architecture.md)。
3. [CLI 架構](ai-maintainer-instructions/cli/architecture.md)。
4. [安裝器架構](ai-maintainer-instructions/release/installer-architecture.md)。
5. [AI 行為評估資料集與本地使用說明](evals/README.md)。

## 6. 授權

1. 本專案自有資源採用 [MIT License](LICENSE)，允許個人及商業使用、修改與散布，詳細條款以 LICENSE 為準。
2. 第三方依賴及資源適用各自的授權條款。
3. 使用者自行產生的工作紀錄及業務程式碼不因使用本工具而適用本專案的 MIT 授權。

