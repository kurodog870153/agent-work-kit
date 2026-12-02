# Agent Work Kit

Agent Work Kit（`agent-work-kit`）提供 Work 與 Tooling 兩個 Skill，協助你釐清需求、規劃與執行工作、保存驗收結果，並選擇適用的工具規範。

## 1. 功能

1. **Work：需求釐清**：逐題確認需求，保留原始 Requests、Current State、問答及決策證據，之後可從同一份 Discussion 繼續。
2. **Work：任務規劃**：Host 依需求關聯至少一份實際 Discussion；規劃完整交付規格、相依及必要 Criteria。
3. **Work：任務執行與驗收**：保存 Execution、Attempt、結果與證據，分別記錄 TASK 與需求兩層驗收；必要驗收全部通過才能完成 TASK。
4. **Work：需求修訂**：調整既有需求影響的 TASK 或建立獨立新 TASK，受影響的驗收須重新確認，既有歷史與未受影響的結果保留。
5. **Tooling：工具規範**：依實際操作選擇並驗證適用的工具政策；由 Host 提供、授權與執行工具。

正常業務的正式資料只透過 Work CLI 讀寫，以 Discussion、TASK、Execution、Acceptance 與 Correction 記錄保存；已發布的歷史不可覆寫，錯誤以 Correction 或合法修訂處理。授權的離線資料修復另見第 4 節。外部檔案由 Host 管理，必要資訊透過 Discussion 保存。Skill CLI 負責依需要載入 Skill 的指令。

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
2. Work 透過 `work task plan`、`work task preview` 產生具獨立 ID 與 Digest 的整體工作 Preview；使用 `work task preview-context` 檢查完整候選、固定需求、限制、差異及驗收條件。
3. 明確同意該 Preview Digest 後，Work 才能透過 `work task apply` 核對批准內容與相依版本及集合，逐筆原子發布正式 TASK；部分失敗保留 Preview 以便核對恢復。這一步不會開始執行；不提供直接寫入的 `task create`／`task revise` 命令。

若中途離開，稍後在新的對話請 Work 繼續同一份 Discussion，它會從已保存的記錄接續尚未回答的問題。要開始工作時，指定正式 TASK、使用 `work task context` 檢查固定規格、目前影響、前置與證據並明確授權執行；執行、驗收與修訂都會保存在 Work 記錄，可從 Discussion、TASK、Execution 追溯到 Acceptance。

Tooling 是獨立的 Skill，不依賴 Work 或 Global Instructions，可以單獨使用；Work 的操作需要工具規範時，Host 也會動態載入 Tooling。載入 Tooling 不代表授權執行工具。

Work 的 Task 按需組合適用技術規範，將必要限制、決策及驗收標準保存至正式 TASK；Execute 以正式 TASK 為依據自主執行、驗證與記錄，不重新載入 Task 技術指令。Work／Skill CLI 保持正式資料與指令來源的既有責任邊界。

## 4. 正式紀錄離線修復

Host 僅在取得修復授權、完整備份原始資料並隔離所有寫入後，對副本使用現行契約。以下為單筆 Discussion 的使用例；實際 ID、版本與路徑須取自副本，其他 Record 查詢依 Describe 的現行介面選擇。

```bash
work record validate --request record.json
work describe --contract work-discussion
# Host 依契約與原始證據修改副本 record.json，再反覆驗證
work record validate --request record.json
work record seal --request record.json
# Host 另行保存成功回應的 data（完整 Record Envelope）到隔離副本的正確位置
work discussion show --root repaired-copy --id disc-1 --version 1
work discussion history --root repaired-copy --id disc-1
work status --root repaired-copy
```

1. Validate 回報單筆結果及 Digest 狀態；不符現行 canonical Digest 不等同舊資料遭竄改。錯誤行列以 envelope 或 record JSON 為基準；無可靠 JSON Pointer 時省略。
2. Seal 回傳完整正式 Envelope，CLI 外層成功回應的 `data` 才是儲存內容。兩個命令不存取 Store、不修改檔案、不產生批准。
3. Host 應檢查修復後各必要的 pinned version、實際引用、歷史及原始語意、證據，並經確認及另行授權才替換；無法確認時保留原始備份、不替換或宣稱修復完成。現有查詢不保證全資料集一致性或外部證據真實。
4. Issue #153 移除 Source：不能僅刪除 `source_ids`、`link_sources` 就宣稱有效的 Discussion/TASK 歷史，也不得捏造 Discussion、使用者確認、證據或版本。缺乏可靠對應時停止該紀錄修復。
5. 不提供舊版 Parser、自動 Migration 或直接修改正式檔案的命令；正常業務的 Revise/Correction、Preview/Apply、正式歷史與批准保護維持不變。

## 5. 進一步閱讀

1. [AI 維護規範入口](ai-maintainer-instructions/README.md)。
2. [Skill 架構](ai-maintainer-instructions/skills/architecture.md)。
3. [Rust 架構](ai-maintainer-instructions/rust/architecture.md)。
4. [安裝器架構](ai-maintainer-instructions/release/installer-architecture.md)。

## 6. 授權

本專案採用 [PolyForm Noncommercial License 1.0.0](LICENSE)。商業用途需要著作權人另行授權；詳細條款以 [LICENSE](LICENSE) 為準。

