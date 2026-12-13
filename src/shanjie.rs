use std::path::{Path, PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONERROR, MB_OK, SW_SHOWNORMAL,
};

const SHANJIE_DEFAULT_DIR: &str = r"C:\Program Files\Shanjie";

/// Shanjie 支援的字根顯示模式（可自動從登錄檔偵測，也可在螢幕鍵盤上手動切換預覽）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegendMode {
    /// 標準注音（大千 41 鍵）
    ZhuyinStandard,
    /// 倚天 41 鍵注音
    ZhuyinEten,
    /// 小鶴雙拼字根提示
    ShuangpinFlypy,
    /// 純英數 / 漢語拼音
    PinyinAscii,
}

impl LegendMode {
    pub fn label(self) -> &'static str {
        match self {
            LegendMode::ZhuyinStandard => "注音(標準)",
            LegendMode::ZhuyinEten => "注音(倚天)",
            LegendMode::ShuangpinFlypy => "雙拼(小鶴)",
            LegendMode::PinyinAscii => "拼音 / EN",
        }
    }

    pub fn next(self) -> Self {
        match self {
            LegendMode::ZhuyinStandard => LegendMode::ZhuyinEten,
            LegendMode::ZhuyinEten => LegendMode::ShuangpinFlypy,
            LegendMode::ShuangpinFlypy => LegendMode::PinyinAscii,
            LegendMode::PinyinAscii => LegendMode::ZhuyinStandard,
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ShanjieEnv {
    pub install_dir: PathBuf,
    pub tip_dll: PathBuf,
    pub host_exe: PathBuf,
    pub settings_exe: PathBuf,
    pub detected_mode: LegendMode,
    pub dark_mode: bool,
}

impl ShanjieEnv {
    /// 檢查系統是否已安裝 Shanjie 輸入法，若未安裝則回傳錯誤說明
    pub fn detect() -> Result<Self, String> {
        let dir = Self::find_install_dir()
            .ok_or_else(|| {
                "找不到已安裝的 Shanjie 輸入法（未偵測到 C:\\Program Files\\Shanjie\\shanjie_tip.dll）。\n\n請先安裝 Shanjie 輸入法後再啟動此螢幕小鍵盤。".to_string()
            })?;

        let tip_dll = dir.join("shanjie_tip.dll");
        let host_exe = dir.join("shanjie-host.exe");
        let settings_exe = dir.join("shanjie-settings.exe");

        if !tip_dll.is_file() || !host_exe.is_file() {
            return Err(format!(
                "Shanjie 安裝目錄不完整：{}\n缺少 shanjie_tip.dll 或 shanjie-host.exe。",
                dir.display()
            ));
        }

        let detected_mode = read_shanjie_legend_mode();
        let dark_mode = read_system_dark_mode();

        Ok(Self {
            install_dir: dir,
            tip_dll,
            host_exe,
            settings_exe,
            detected_mode,
            dark_mode,
        })
    }

    fn find_install_dir() -> Option<PathBuf> {
        let default = PathBuf::from(SHANJIE_DEFAULT_DIR);
        if default.join("shanjie_tip.dll").is_file() {
            return Some(default);
        }

        // 備援：嘗試從 HKCU\Software\Shanjie 或 HKLM\SOFTWARE\Shanjie 尋找路徑
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            if let Some(p) = query_reg_string(root, w!("Software\\Shanjie"), w!("InstallDir")) {
                let candidate = PathBuf::from(p);
                if candidate.join("shanjie_tip.dll").is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    pub fn refresh_theme_and_settings(&mut self) -> bool {
        let new_dark = read_system_dark_mode();
        let changed = new_dark != self.dark_mode;
        self.dark_mode = new_dark;
        changed
    }

    /// 啟動 Shanjie 原生設定視窗 (`shanjie-settings.exe`)
    pub fn open_settings(&self) {
        if !Path::new(&self.settings_exe).is_file() {
            return;
        }
        let mut path_utf16: Vec<u16> = self
            .settings_exe
            .as_os_str()
            .encode_wide_vec();
        path_utf16.push(0);

        let mut dir_utf16: Vec<u16> = self.install_dir.as_os_str().encode_wide_vec();
        dir_utf16.push(0);

        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(path_utf16.as_ptr()),
                PCWSTR::null(),
                PCWSTR(dir_utf16.as_ptr()),
                SW_SHOWNORMAL,
            );
        }
    }
}

trait OsStrWideExt {
    fn encode_wide_vec(&self) -> Vec<u16>;
}

impl OsStrWideExt for std::ffi::OsStr {
    fn encode_wide_vec(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().collect()
    }
}

pub fn show_missing_shanjie_dialog(msg: &str) {
    let mut text: Vec<u16> = msg.encode_utf16().collect();
    text.push(0);
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            w!("需要安裝 Shanjie 輸入法"),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// 讀取 `HKCU\Software\Shanjie` 中的 `KeyScheme` / `Layout` 自動對應鍵盤表面刻字
/// KeyScheme: 0=標準注音, 1=倚天/其他注音, 2=雙拼, 3=漢語拼音 (亦相容字串儲存格式)
pub fn read_shanjie_legend_mode() -> LegendMode {
    let subkey = w!("Software\\Shanjie");

    if let Some(s) = query_reg_string(HKEY_CURRENT_USER, subkey, w!("KeyScheme")) {
        let lower = s.to_ascii_lowercase();
        if lower.contains("shuang") || lower.contains("flypy") || s.contains("雙拼") {
            return LegendMode::ShuangpinFlypy;
        }
        if lower.contains("pinyin") || s.contains("拼音") {
            return LegendMode::PinyinAscii;
        }
        if lower.contains("eten") || s.contains("倚天") {
            return LegendMode::ZhuyinEten;
        }
        return LegendMode::ZhuyinStandard;
    }

    if let Some(v) = query_reg_dword(HKEY_CURRENT_USER, subkey, w!("KeyScheme")) {
        return match v {
            1 => {
                // 若 Layout 指定倚天則顯示倚天，否則預設標準注音
                if query_reg_dword(HKEY_CURRENT_USER, subkey, w!("Layout")) == Some(1) {
                    LegendMode::ZhuyinEten
                } else {
                    LegendMode::ZhuyinEten
                }
            }
            2 => LegendMode::ShuangpinFlypy,
            3 => LegendMode::PinyinAscii,
            _ => {
                if query_reg_dword(HKEY_CURRENT_USER, subkey, w!("Layout")) == Some(1) {
                    LegendMode::ZhuyinEten
                } else {
                    LegendMode::ZhuyinStandard
                }
            }
        };
    }

    // 預設採用台灣最常用的標準注音刻字
    LegendMode::ZhuyinStandard
}

/// 螢幕鍵盤字體大小檔位（同時連動鍵帽刻字大小、候選字槽高度與 Shanjie 原生 `CandidateSize`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontScale {
    Small,
    Normal,
    Large,
    ExtraLarge,
}

impl FontScale {
    pub fn from_u32(v: u32) -> Self {
        match v {
            0 => Self::Small,
            1 => Self::Normal,
            2 => Self::Large,
            _ => Self::ExtraLarge,
        }
    }

    pub fn to_u32(self) -> u32 {
        match self {
            Self::Small => 0,
            Self::Normal => 1,
            Self::Large => 2,
            Self::ExtraLarge => 3,
        }
    }

    pub fn factor(self) -> f32 {
        match self {
            Self::Small => 0.86,
            Self::Normal => 1.0,
            Self::Large => 1.18,
            Self::ExtraLarge => 1.38,
        }
    }

    /// 對應的候選字槽高度（DIP），確保特大候選字也能完整塞進槽位不超出
    pub fn cand_bar_height(self) -> f32 {
        match self {
            Self::Small => 44.0,
            Self::Normal => 50.0,
            Self::Large => 58.0,
            Self::ExtraLarge => 66.0,
        }
    }

    /// 對應 Shanjie 的 `CandidateSize` 登錄檔數值（0=標準, 1=偏大, 2=特大）
    pub fn shanjie_cand_size(self) -> u32 {
        match self {
            Self::Small | Self::Normal => 0,
            Self::Large => 1,
            Self::ExtraLarge => 2,
        }
    }

    pub fn toolbar_label(self) -> &'static str {
        match self {
            Self::Small => "字體: 小",
            Self::Normal => "字體: 中",
            Self::Large => "字體: 大",
            Self::ExtraLarge => "字體: 特大",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Small => Self::Normal,
            Self::Normal => Self::Large,
            Self::Large => Self::ExtraLarge,
            Self::ExtraLarge => Self::Small,
        }
    }
}

pub fn load_osk_font_scale() -> FontScale {
    query_reg_dword(
        HKEY_CURRENT_USER,
        w!("Software\\Shanjie\\Osk"),
        w!("FontScale"),
    )
    .map(FontScale::from_u32)
    .unwrap_or(FontScale::Normal)
}

pub fn save_osk_font_scale(scale: FontScale) {
    let _ = set_reg_dword(
        HKEY_CURRENT_USER,
        w!("Software\\Shanjie\\Osk"),
        w!("FontScale"),
        scale.to_u32(),
    );
}

/// 當螢幕鍵盤顯示時：
///   1. 將 Shanjie 的 `CandidateVertical` 暫時切換為 `0`（橫排）
///   2. 將 Shanjie 的 `CandidateSize` 同步為與螢幕鍵盤匹配的字體大小
/// 當螢幕鍵盤隱藏或關閉時，自動無痕還原使用者原本的直排/字體設定！
pub struct HorizontalCandidateGuard {
    saved_vertical: Option<u32>,
    saved_size: Option<u32>,
    active: bool,
}

impl HorizontalCandidateGuard {
    pub fn new() -> Self {
        Self {
            saved_vertical: None,
            saved_size: None,
            active: false,
        }
    }

    pub fn engage(&mut self, scale: FontScale) {
        let subkey = w!("Software\\Shanjie");
        if !self.active {
            let cur_vert = query_reg_dword(HKEY_CURRENT_USER, subkey, w!("CandidateVertical"));
            let cur_size = query_reg_dword(HKEY_CURRENT_USER, subkey, w!("CandidateSize"));
            self.saved_vertical = Some(cur_vert.unwrap_or(1));
            self.saved_size = Some(cur_size.unwrap_or(0));
            self.active = true;
        }
        let _ = set_reg_dword(HKEY_CURRENT_USER, subkey, w!("CandidateVertical"), 0);
        let _ = set_reg_dword(
            HKEY_CURRENT_USER,
            subkey,
            w!("CandidateSize"),
            scale.shanjie_cand_size(),
        );
    }

    pub fn update_scale(&mut self, scale: FontScale) {
        if self.active {
            let _ = set_reg_dword(
                HKEY_CURRENT_USER,
                w!("Software\\Shanjie"),
                w!("CandidateSize"),
                scale.shanjie_cand_size(),
            );
        }
    }

    pub fn restore(&mut self) {
        if !self.active {
            return;
        }
        let subkey = w!("Software\\Shanjie");
        if let Some(orig_v) = self.saved_vertical.take() {
            let _ = set_reg_dword(subkey_root(), subkey, w!("CandidateVertical"), orig_v);
        }
        if let Some(orig_s) = self.saved_size.take() {
            let _ = set_reg_dword(subkey_root(), subkey, w!("CandidateSize"), orig_s);
        }
        self.active = false;
    }
}

const fn subkey_root() -> HKEY {
    HKEY_CURRENT_USER
}

impl Drop for HorizontalCandidateGuard {
    fn drop(&mut self) {
        self.restore();
    }
}

fn set_reg_dword(root: HKEY, subkey: PCWSTR, name: PCWSTR, val: u32) -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegCreateKeyW(root, subkey, &mut hkey) != ERROR_SUCCESS {
            return false;
        }
        let bytes = val.to_le_bytes();
        let status = RegSetValueExW(hkey, name, 0, REG_DWORD, Some(&bytes));
        let _ = RegCloseKey(hkey);
        status == ERROR_SUCCESS
    }
}

/// 讀取 `HKCU\Software\Shanjie` 中的 `ShiftSide` 設定（0 = 兩側皆可, 1 = 左 Shift, 2 = 右 Shift）
pub fn read_shanjie_shift_side() -> u32 {
    query_reg_dword(HKEY_CURRENT_USER, w!("Software\\Shanjie"), w!("ShiftSide")).unwrap_or(0)
}

/// 與 `shanjie_tip.dll` 相同，讀取 `Themes\Personalize` 的 `AppsUseLightTheme`
pub fn read_system_dark_mode() -> bool {
    let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    match query_reg_dword(HKEY_CURRENT_USER, subkey, w!("AppsUseLightTheme")) {
        Some(0) => true,
        Some(_) => false,
        None => true,
    }
}

fn query_reg_dword(root: HKEY, subkey: PCWSTR, name: PCWSTR) -> Option<u32> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, subkey, 0, KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return None;
        }
        let mut data: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let mut kind = REG_VALUE_TYPE::default();
        let status = RegQueryValueExW(
            hkey,
            name,
            None,
            Some(&mut kind),
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        if status == ERROR_SUCCESS && kind == REG_DWORD {
            Some(data)
        } else {
            None
        }
    }
}

fn query_reg_string(root: HKEY, subkey: PCWSTR, name: PCWSTR) -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, subkey, 0, KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return None;
        }
        let mut size: u32 = 0;
        let mut kind = REG_VALUE_TYPE::default();
        let status = RegQueryValueExW(hkey, name, None, Some(&mut kind), None, Some(&mut size));
        if status != ERROR_SUCCESS || kind != REG_SZ || size < 2 {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (size as usize + 1) / 2];
        let status = RegQueryValueExW(
            hkey,
            name,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        if status != ERROR_SUCCESS {
            return None;
        }
        while buf.last() == Some(&0) {
            buf.pop();
        }
        String::from_utf16(&buf).ok()
    }
}
