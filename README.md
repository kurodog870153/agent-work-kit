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

### 3.1 第一次使用 Work

安裝後，在要工作的專案目錄開啟 Codex 或 Claude Code，依你使用的工具輸入下列其中一個指令。

1. **Codex**　`$work 修正設定頁的拼字錯誤`
2. **Claude Code**　`/work 修正設定頁的拼字錯誤`

把範例文字換成自己的目標即可。像拼字修正這類範圍明確的小事，AI 可在你授權的範圍內直接處理、驗證並回報。需要保留正式紀錄時，可以直接在指令中說明，也可以在 AI 提出建議時再選擇。

### 3.2 保存正式紀錄或續作

1. **保留需求與決策**。例如「討論快取失效策略，並把需求與決策記到 Discussion」。之後可以請 AI 從同一份 Discussion 繼續。
2. **規劃交付與驗收**。例如「根據這份 Discussion 規劃聯絡表單的交付成果與驗收條件」。AI 會準備 TASK 候選供你審查。確認實際候選後，再明確批准該版本並授權發布。
3. **執行或接續既有 TASK**。例如「接續執行 TASK `<ID>`，完成後記錄驗收結果」。提供 TASK ID 和執行授權，AI 會依正式規格與前置成果執行，並保存結果及驗收證據。必要驗收全部通過後，TASK 才能完成。

候選批准、發布授權與執行授權各自獨立。在各項前置條件都滿足時，可以在同一則回覆中分別給予。詳細流程見 [Skill 架構的 Work 章節](ai-maintainer-instructions/skills/architecture.md#4-work-skill)。

### 3.3 單獨使用 Tooling

只想確認某項操作適用的工具規範時，可以單獨啟用 Tooling。這也適用於未啟用 Global Instructions 的安裝。例如，請 AI 先確認透過 MCP 讀取專案檔案時應遵守哪些規範。

1. **Codex**　`$tooling 先確認透過 MCP 讀取這個專案檔案時適用的工具規範`
2. **Claude Code**　`/tooling 先確認透過 MCP 讀取這個專案檔案時適用的工具規範`

AI 會依操作目標與目前可用的工具選擇規範。實際操作仍須符合你在 Codex 或 Claude Code 中給予的授權。

## 4. 正式紀錄離線修復

離線修復須另外授權、完整備份原始資料並隔離所有寫入，只在副本上驗證及處理。修復必須保留原始需求、確認、歷史及證據；無法確認資料語意或一致性時，保留備份並停止受影響的修復。

修復能力與資料完整性限制見 [CLI 架構](ai-maintainer-instructions/cli/architecture.md#4-公開契約與資料流)，Host 審查與替換責任見 [Skill 架構](ai-maintainer-instructions/skills/architecture.md#4-work-skill)。

## 5. 進一步閱讀

1. [AI 維護規範入口](ai-maintainer-instructions/README.md)。
2. [Skill 架構](ai-maintainer-instructions/skills/architecture.md)。
3. [CLI 架構](ai-maintainer-instructions/cli/architecture.md)。
4. [安裝器架構](ai-maintainer-instructions/release/installer-architecture.md)。

## 6. 授權

本專案自有資源採用 [MIT License](LICENSE)，允許個人及商業使用、修改與散布，詳細條款以 LICENSE 為準。第三方依賴及資源仍適用各自的授權條款；使用者自行產生的工作紀錄及業務程式碼不因使用本工具而適用本專案的 MIT 授權。

