<div align="center">
  <img src="assets/icon.png" alt="善解螢幕鍵盤 Icon" width="96" />
  <h1>善解螢幕鍵盤 (BopoMola-OSK / shanjie-osk)</h1>
  <p>專為 <strong><a href="https://github.com/Nanako0129/BopoMola">善解 (Shanjie / BopoMola)</a></strong> 輸入法打造的純 Rust 原生 Win32 + Direct2D 螢幕小鍵盤</p>
</div>

---

## 特色功能

- **純 Rust 原生輕量架構**：僅依賴微軟官方 `windows` crate，無瀏覽器核心或跨平台肥大框架，單一 `.exe` 約 **240 KB**、啟動零延遲。
- **真正不搶焦點 (`WS_EX_NOACTIVATE` + `MA_NOACTIVATE`)**：點擊任何按鍵或拖曳視窗時，目標程式（瀏覽器、記事本、終端機等）的輸入游標完全不會失焦。
- **Android 式自動彈出 / 收起**：背景透過 Win32 `GetGUIThreadInfo` 與 Windows UI Automation (`IUIAutomation`) 偵測文字輸入框，點進輸入框自動彈出、點擊外部空白處自動收起（含防誤觸保護，滑過 YouTube 搜尋建議清單不會誤關）。
- **候選字直接停駐在鍵盤上**：透過 `SetWinEventHook` 即時將善解的 `ShanjieDevCandidate` 與 `ShanjieModeHint` 吸附進螢幕鍵盤頂部的「候選字區」槽位，並於顯示期間自動切換為橫排、收起時自動還原設定。
- **多字根表面刻字切換**：內建 **標準注音**、**倚天注音**、**小鶴雙拼**、**拼音 / EN** 四種字根刻字，並自動讀取 `HKCU\Software\Shanjie` 設定與 Windows 深淺色主題。
- **四段字體大小與系統匣常駐**：支援 `小 / 中 / 大 / 特大` 四段縮放，並內建右下角系統匣選單（顯示/隱藏、自動彈出開關、字體大小、開啟善解設定、完全結束程式）。

---

## 畫面截圖

> 歡迎自行將執行畫面截圖存為 `assets/screenshot.png`（目前尚未於無頭環境擷取實機桌面截圖）。

<!-- ![善解螢幕鍵盤截圖](assets/screenshot.png) -->

---

## 系統需求

1. **作業系統**：Windows 10 / Windows 11 (x64)
2. **必要前置軟體**：須先安裝 **[善解 (Shanjie / BopoMola)](https://github.com/Nanako0129/BopoMola)** 輸入法（程式啟動時會檢查 `C:\Program Files\Shanjie\shanjie_tip.dll` 與 `shanjie-host.exe`）。

---

## 建置與執行

### 環境需求
- Rust 工具鏈 (`rustc` / `cargo`)
- Visual Studio 2022 Build Tools (MSVC C++ 建置工具與 Windows SDK `rc.exe`)

### 編譯 Release 版本

直接執行專案根目錄的建置腳本：

```bat
build.bat
```

或手動載入 MSVC 環境後編譯：

```bat
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
cargo build --release
```

編譯完成後，執行檔位於：

```text
target\release\shanjie-osk.exe
```

---

## 專案結構

```text
.
├── assets/
│   ├── app.ico           # 多解析度應用程式圖示 (16x16 ~ 256x256)
│   ├── app.rc            # Windows 資源腳本
│   └── icon.png          # README 展示用圖示
├── src/
│   ├── main.rs           # Win32 不搶焦點主視窗、事件迴圈與自動彈出狀態機
│   ├── renderer.rs       # Direct2D / DirectWrite 向量渲染與深淺色主題
│   ├── layout.rs         # 五列鍵盤配列與高 DPI 幾何排版
│   ├── input.rs          # SendInput + ScanCode 注入、黏滯修飾鍵與中英切換
│   ├── shanjie.rs        # Shanjie 安裝驗證、登錄檔設定同步與字體檔位管理
│   ├── focus_watcher.rs  # 背景輸入框焦點偵測 (Win32 Caret + UI Automation)
│   ├── cand_dock.rs      # Shanjie 候選字窗與模式提示即時吸附模組
│   └── tray.rs           # 系統匣常駐圖示與右鍵選單
├── build.rs              # 編譯期自動嵌入 Icon 資源
├── build.bat             # 一鍵建置腳本
└── Cargo.toml
```
