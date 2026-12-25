# Agent Work Kit Release 安裝

每個 ZIP 對應一個 Host 與平台，包含預編譯 Work CLI 與 Skill CLI、Work 與 Tooling Skill、兩個 Skill 共用的 Shared 指令資源、選用的 Global Instructions 及安裝器。Host 可選 Codex 或 Claude Code。

## 1. 下載

### 1.1 使用下載器

1. 從所選的 [GitHub Release](https://github.com/kurodog870153/agent-work-kit/releases) 下載 Windows 的 `install-agent-work-kit-from-github-release.bat` 或 macOS 的 `install-agent-work-kit-from-github-release.command`。從終端執行後，下載器會取得該版本與所選 Host 的 ZIP，檢查 SHA-256 及 ZIP 內容，再交給套件安裝器。
2. 互動終端預設顯示 ZIP 下載進度。取得檔案總大小時會顯示百分比，大小未知時則顯示傳輸活動。CI、`--non-interactive` 或輸出重新導向時，只顯示下載、驗證及啟動安裝器的階段訊息。非互動執行須指定 `--host codex` 或 `--host claude`。

### 1.2 手動下載 ZIP

1. 從同一個 [GitHub Release](https://github.com/kurodog870153/agent-work-kit/releases) 下載 `SHA256SUMS.txt` 及適用平台的 ZIP。
   1. Codex Windows x64：`agent-work-kit-v<版本>-codex-windows-x64-msvc.zip`
   2. Claude Code Windows x64：`agent-work-kit-v<版本>-claude-windows-x64-msvc.zip`
   3. Codex macOS ARM64：`agent-work-kit-v<版本>-codex-macos-arm64.zip`
   4. Claude Code macOS ARM64：`agent-work-kit-v<版本>-claude-macos-arm64.zip`
2. `<版本>` 是 Release tag 去掉開頭 `v` 的版本。把所選 ZIP 與 `SHA256SUMS.txt` 放在同一目錄。

## 2. 驗證 ZIP

1. 手動下載 ZIP 後，先切換到下載目錄，再將所屬平台的整段命令貼上執行。版本由清單辨識。
2. 命令會從 `SHA256SUMS.txt` 找出所選 Host 與平台的 ZIP 項目，再比對 SHA-256。先將下列 `<host>` 換成 `codex` 或 `claude`。
3. 找不到項目、ZIP 或雜湊不符時，不要解壓或執行安裝器。
4. 正式 Release 發佈流程會為四個 ZIP、兩個下載器及 `SHA256SUMS.txt` 建立 Artifact Attestation。下載後也應核對資產的來源與 digest。
5. `SHA256SUMS.txt` 只證明下載檔與清單一致；仍須確認兩者來自預期的 GitHub Release。

### 2.1 Windows x64：在 PowerShell 執行

1. 在 PowerShell 執行下列驗證命令。

   ```powershell
   & {
     $hostName = '<host>'
     $entries = @(Select-String -LiteralPath .\SHA256SUMS.txt -Pattern "^[0-9a-fA-F]{64}\s+agent-work-kit-v.+-$hostName-windows-x64-msvc\.zip$" |
       ForEach-Object { $_.Line })
     if ($entries.Count -ne 1) { throw 'SHA256SUMS.txt 中找不到唯一的 Windows ZIP 項目' }
     $parts = $entries[0] -split '\s+', 3
     $expected, $zip = $parts[0], $parts[1]
     if ($expected -cnotmatch '^[0-9a-fA-F]{64}$') { throw 'SHA-256 格式不正確' }
     $actual = (Get-FileHash -LiteralPath ".\$zip" -Algorithm SHA256 -ErrorAction Stop).Hash
     if ($actual -ine $expected) { throw "SHA-256 不符：$zip" }
     Write-Host "SHA-256 驗證通過：$zip"
   }
   ```

### 2.2 macOS ARM64：在 Terminal 執行

1. 在 Terminal 執行下列驗證命令。

   ```sh
   (
   host='<host>'
   count=$(awk -v host="$host" '$2 ~ "^agent-work-kit-v.+-" host "-macos-arm64[.]zip$" { n++ } END { print n+0 }' SHA256SUMS.txt) || exit 1
   if [ "$count" -ne 1 ]; then
     echo 'SHA256SUMS.txt 中找不到唯一的 macOS ZIP 項目' >&2
     exit 1
   fi
   zip=$(awk -v host="$host" '$2 ~ "^agent-work-kit-v.+-" host "-macos-arm64[.]zip$" { print $2 }' SHA256SUMS.txt) || exit 1
   expected=$(awk -v host="$host" '$2 ~ "^agent-work-kit-v.+-" host "-macos-arm64[.]zip$" { print $1 }' SHA256SUMS.txt) || exit 1
   if ! printf '%s\n' "$expected" | grep -Eq '^[[:xdigit:]]{64}$'; then
     echo 'SHA-256 格式不正確' >&2
     exit 1
   fi
   if [ ! -f "$zip" ]; then
     echo "找不到 ZIP：$zip" >&2
     exit 1
   fi
   actual=$(shasum -a 256 "$zip" | awk '{ print $1 }') || exit 1
   if [ "$actual" != "$expected" ]; then
     echo "SHA-256 不符：$zip" >&2
     exit 1
   fi
   echo "SHA-256 驗證通過：$zip"
   )
   ```

## 3. 解壓並安裝

### 3.1 解壓並切換目錄

1. 驗證 ZIP 通過後解壓，並在 PowerShell 或 Terminal 切換到解壓後的根目錄。下列命令都從該目錄執行。

### 3.2 預覽安裝動作

1. 以下範例只列出預計動作，不修改正式安裝目標。Work、Tooling、Shared 與 Work／Skill CLI 一律共同安裝。
2. 在 Windows PowerShell 執行下列命令。

   ```powershell
   .\install-agent-work-kit-from-package.bat --dry-run
   ```

3. 在 macOS Terminal 執行下列命令。

   ```sh
   ./install-agent-work-kit-from-package.command --dry-run
   ```

4. macOS 若顯示「權限不足」，依下列步驟處理。
   1. 先依上一節確認 ZIP 與 `SHA256SUMS.txt` 來自預期的 Release，且雜湊相符。
   2. 在解壓後的根目錄執行 `chmod +x install-agent-work-kit-from-package.command`，再重試上方命令。
   3. 若不想更改權限，可直接執行 `bash install-agent-work-kit-from-package.command --dry-run`。

### 3.3 執行安裝

1. 確認預計動作後，移除 `--dry-run` 執行安裝。
2. 在 Windows PowerShell 執行下列命令。

   ```powershell
   .\install-agent-work-kit-from-package.bat
   ```

3. 在 macOS Terminal 執行下列命令。

   ```sh
   ./install-agent-work-kit-from-package.command
   ```

4. 安裝器每次共同安裝 Work、Tooling、Shared 與 Work／Skill CLI，實體資源集中在 `<install_dir>/skills` 與 `<install_dir>/bin`，狀態檔位於 `<install_dir>/install-state.json`。
5. Host Skills 目錄只安裝 Work／Tooling 的實體 `SKILL.md`，由 Installer 注入 Bootstrap、Root、必要 CLI 及安裝狀態等絕對路徑，Runtime 指令樹不保留入口副本；Release ZIP 的 `README.md` 不會被複製到正式安裝目錄。
6. 互動模式會詢問 Host；非互動模式必須指定 `--host`，且須與 ZIP 相符。
7. Codex 的 Global Instructions 目標是 `~/.codex/AGENTS.md`，Claude Code 是 `~/.claude/CLAUDE.md`。
8. 安裝器會先驗證包內 manifest、Host、平台及 binary，再修改正式目標。

### 3.4 可用參數

1. 其他參數接在入口檔名後面，多個參數以空白分隔。
   1. `--help` 或 `-h`：顯示用法，不安裝。
   2. `--host codex|claude`：選擇 Host；非互動模式必填。
   3. `--global-instructions yes|no`：啟用或停用 Global Instructions。
   4. `--base-dir <path>`：指定基底目錄，預設為使用者 Home。Codex 固定附加 `.agents/agent-work-kit`，Claude Code 固定附加 `.claude/agent-work-kit`。路徑含空白時須加引號。
   5. `--instructions-dir <path>`：指定 Global Instructions 所在目錄；路徑含空白時須加引號。
   6. `--non-interactive`：依指定參數與預設設定執行，不讀取互動輸入。Global Instructions 若需要另行授權，會保留原檔並繼續安裝其餘資源。
   7. `--dry-run`：列出預計動作，不修改正式安裝目標。
   8. `--verbose`：顯示較詳細的診斷資訊。
   9. `--response-language <language>` 設定回覆語言偏好。語言名稱含空白時須加引號。

### 3.5 安裝時的確認

1. 選定 Host 與安裝基底後，互動安裝會列出三個將完整取代的目錄，供使用者確認一次。若不繼續，本次安裝不會開始。若上一次有可安全復原的中斷交易，安裝器會在詢問本次設定前先復原。
2. Global Instructions 有獨立授權。目標已有不同內容，且無同組安裝的管理證據時，互動模式會詢問是否取代。未取得授權時，保留原檔並繼續安裝其餘資源。
3. 非互動模式依參數與預設設定執行。Dry Run 只列出計畫。偵測到待處理交易時，Dry Run 會回報並退出，不執行復原。

### 3.6 安裝狀態與重新安裝

#### 3.6.1 狀態檔與 Skill 入口

1. 安裝器管理每組安裝的 `install-state.json`。請讓安裝器建立與更新此檔案。未指定 `--base-dir` 時，以使用者 Home 為基底。

| Host | 預設狀態檔位置 |
| --- | --- |
| Codex | `~/.agents/agent-work-kit/install-state.json` |
| Claude Code | `~/.claude/agent-work-kit/install-state.json` |

2. 自訂基底時，Skill 入口位於該基底下，原本的 Home 入口保留。Codex 使用 `<base_dir>/.agents/skills/{work,tooling}/SKILL.md`，Claude Code 使用 `<base_dir>/.claude/skills/{work,tooling}/SKILL.md`。Host 沿用原有探索設定，Shared 由 Work 與 Tooling 共用。

#### 3.6.2 重新安裝

1. 使用原本的 Host。若曾指定 `--base-dir <path>`，請再次提供**相同的基底目錄**。
2. 安裝器會完整取代所選 Host 下的 `agent-work-kit/`、`skills/work/` 與 `skills/tooling/`，包含其中的自訂與額外檔案。請將需要保留的自訂內容放在這三個目錄之外。其他 Host 和第三方 Skill 會保留。
3. 既有資源有異動，或缺少有效的 State，仍可重新安裝。安裝器會先檢查路徑與權限，再驗證重新部署的資源。

#### 3.6.3 語言與 Global Instructions

| 設定 | 無合法同組 State | 有合法同組 State |
| --- | --- | --- |
| 回覆語言 | 預設 `auto`，由 Host 判斷 | 沿用 State 的偏好 |
| Global Instructions | 預設啟用 | 沿用 State 的設定 |

1. Source、Package 和 Downloader 都支援 `--response-language <language>`，例如 `--response-language "繁體中文"`。明確指定時優先使用該值。
   1. 同一 Host、同一基底的合法 State 可提供設定，即使既有資源已異動。
   2. 互動安裝先決定是否納入 Global Instructions，啟用且未指定語言時才詢問回覆語言。留空會接受預設。
   3. Dry Run 會顯示所選語言。
2. Work、Tooling 與已啟用的 Global Instructions 共用同組安裝的語言偏好。實際回覆語言由 Host 依適用規範判斷。
3. 使用 `--global-instructions yes|no` 可指定是否啟用。停用、拒絕取代或改位置時會保留舊文件。舊文件及 Host 已載入的指令仍可能影響回覆。

### 3.7 安全警告與錯誤處理

1. 這些 binary 未經 Apple 或 Microsoft 平台簽章，作業系統可能顯示安全警告。確認下載來源、Checksum 與 Attestation 後，再依平台提供的正常操作方式允許執行。
2. 若下載驗證回報 Checksum、Manifest 或平台錯誤，請重新下載同一 Release 的正確 ZIP 與 `SHA256SUMS.txt`。
3. 路徑型態不符、含不安全連結、權限不足或 binary 正在使用時，安裝器會停止並指出原因。安裝鎖以實際作業系統使用者為範圍。不同使用者請各自使用獨立的安裝根目錄、Host 入口與 Global Instructions 目標。
4. 若安裝中斷，請以同一 Host 和基底目錄重新執行安裝器。安裝器只復原現行位置及格式的安全交易。若發現舊位置的交易資料、無法辨識或安全復原的交易，會拒絕安裝並保留原始資料；請保留診斷訊息所指出的交易資料，先由使用者確認並處理。一般無待處理交易的舊版安裝仍可直接覆寫。
