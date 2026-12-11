# Agent Work Kit

Agent Work Kit（`agent-work-kit`）提供 Work 與 Tooling 兩個 Skill，協助你釐清需求、規劃與執行工作、保存驗收結果，並選擇適用的工具規範。

## 1. 功能

1. **Work：需求釐清**：逐題確認需求，保留原始 Requests、Current State、問答及決策證據，之後可從同一份 Discussion 繼續。
2. **Work：任務規劃**：Host 依需求關聯至少一份實際 Discussion；規劃完整交付規格、相依及必要 Criteria。
3. **Work：任務執行與驗收**：保存 Execution、Attempt、結果與證據，分別記錄 TASK 與需求兩層驗收；必要驗收全部通過才能完成 TASK。
4. **Work：需求修訂**：調整既有需求影響的 TASK 或建立獨立新 TASK，受影響的驗收須重新確認，既有歷史與未受影響的結果保留。
5. **Tooling：工具規範**：依實際操作選擇並驗證適用的工具政策；由 Host 提供、授權與執行工具。

正常業務的正式資料只透過 Work CLI 讀寫，以 Discussion、TASK、Execution、Task Acceptance、Requirement Acceptance 與 Correction 記錄保存；已發布的歷史不可覆寫，錯誤以 Correction 或合法修訂處理。授權的離線資料修復另見第 4 節。外部檔案由 Host 管理，必要資訊透過 Discussion 保存。Skill CLI 負責依需要載入 Skill 的指令。

## 2. 安裝

1. [macOS ARM64 安裝腳本](https://github.com/kurodog870153/agent-work-kit/releases/latest/download/install-agent-work-kit-from-github-release.command)
2. [Windows x64 安裝腳本](https://github.com/kurodog870153/agent-work-kit/releases/latest/download/install-agent-work-kit-from-github-release.bat)

安裝步驟與選項請參閱 [Release 安裝指引](docs/release/README.md)。

## 3. 使用方式

在專案中開啟 Codex 或 Claude Code，直接描述想完成的工作。Codex 使用 `$work`，Claude Code 使用 `/work`：

```text
$work 為網站新增聯絡表單，送出後顯示成功或失敗訊息，並驗證必填欄位
```

接著依對話完成規劃：

1. 說明目標與限制。Work 在需要釐清時一次問一個問題，提供編號選項、建議與理由，並保存每一輪的討論進度；明確需求可直接確認。
2. Work 保存整體任務候選，協助審查需求、限制、驗收條件、異動與正式證據。
3. 明確批准該份候選的 Digest 後，Work 才能發布正式 TASK；候選批准與執行授權分開處理，發布不會開始執行工作。

若中途離開，稍後在新的對話請 Work 繼續同一份 Discussion，它會從已保存的記錄接續尚未回答的問題。要開始工作時，指定正式 TASK 並明確授權執行；Work 依已保存的規格、驗收條件與執行阻礙進行工作。執行、驗收與修訂都會保存在 Work 記錄，可從 Discussion、TASK、Execution 追溯到 Acceptance。

Host AI 會透過安裝入口與內建契約探索所需操作；使用者只需描述目標與授權範圍。CLI 的契約與探索設計見 [CLI 架構](ai-maintainer-instructions/cli/architecture.md#4-公開契約與資料流)，Host 的使用責任見 [Skill 架構](ai-maintainer-instructions/skills/architecture.md#35-cli-契約)。

Tooling 是獨立的 Skill，不依賴 Work 或 Global Instructions，可以單獨使用；Work 的操作需要工具規範時，Host 也會動態載入 Tooling。載入 Tooling 不代表授權執行工具。

Work 的 Task 按需組合適用技術規範，將必要限制、決策及驗收標準保存至正式 TASK；Execute 以正式 TASK 為依據自主執行、驗證與記錄，不重新載入 Task 技術指令。Work／Skill CLI 保持正式資料與指令來源的既有責任邊界。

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

