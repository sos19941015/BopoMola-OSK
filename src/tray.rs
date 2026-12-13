use crate::shanjie::FontScale;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, LoadImageW,
    SetForegroundWindow, TrackPopupMenu, HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTSIZE,
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
};

pub const WM_TRAYICON: u32 = WM_APP + 11;
/// 供新版本建置或重新啟動時通知舊的背景常駐實例優雅退出
pub const WM_FORCE_QUIT: u32 = WM_APP + 99;
const TRAY_ICON_ID: u32 = 1001;

pub const CMD_TRAY_TOGGLE_SHOW: u32 = 2001;
pub const CMD_TRAY_TOGGLE_AUTO: u32 = 2002;
pub const CMD_TRAY_SHANJIE_SETTINGS: u32 = 2003;
pub const CMD_TRAY_EXIT: u32 = 2004;
pub const CMD_TRAY_FONT_SMALL: u32 = 2010;
pub const CMD_TRAY_FONT_NORMAL: u32 = 2011;
pub const CMD_TRAY_FONT_LARGE: u32 = 2012;
pub const CMD_TRAY_FONT_XLARGE: u32 = 2013;

/// 載入由 `build.rs` 內嵌於執行檔資源 ID = 1 的專屬 App 圖示
pub fn load_app_icon() -> HICON {
    unsafe {
        if let Ok(hmod) = GetModuleHandleW(None) {
            let hinst: HINSTANCE = hmod.into();
            // MAKEINTRESOURCEW(1)
            let res_id = PCWSTR(1usize as *const u16);
            if let Ok(handle) = LoadImageW(hinst, res_id, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE) {
                if !handle.is_invalid() {
                    return HICON(handle.0);
                }
            }
            if let Ok(icon) = LoadIconW(hinst, res_id) {
                if !icon.is_invalid() {
                    return icon;
                }
            }
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

pub fn add_tray_icon(hwnd: HWND) {
    unsafe {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: load_app_icon(),
            ..Default::default()
        };

        let tip = "善解螢幕鍵盤（左鍵：顯示/隱藏｜右鍵：選單）";
        for (i, ch) in tip.encode_utf16().take(nid.szTip.len() - 1).enumerate() {
            nid.szTip[i] = ch;
        }

        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

pub fn remove_tray_icon(hwnd: HWND) {
    unsafe {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

pub fn show_tray_menu(
    hwnd: HWND,
    is_visible: bool,
    auto_popup: bool,
    font_scale: FontScale,
) -> u32 {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };

        let show_label = if is_visible {
            w!("隱藏螢幕小鍵盤")
        } else {
            w!("顯示螢幕小鍵盤")
        };
        let _ = AppendMenuW(menu, MF_STRING, CMD_TRAY_TOGGLE_SHOW as usize, show_label);

        let auto_flags = MF_STRING | if auto_popup { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(
            menu,
            auto_flags,
            CMD_TRAY_TOGGLE_AUTO as usize,
            w!("像 Android 一樣：點輸入框自動彈出 / 離開自動收起"),
        );

        // 字體大小子選單
        if let Ok(font_menu) = CreatePopupMenu() {
            let items = [
                (CMD_TRAY_FONT_SMALL, FontScale::Small, w!("小 (86%)")),
                (CMD_TRAY_FONT_NORMAL, FontScale::Normal, w!("中 - 標準 (100%)")),
                (CMD_TRAY_FONT_LARGE, FontScale::Large, w!("大 (118% + 候選字偏大)")),
                (CMD_TRAY_FONT_XLARGE, FontScale::ExtraLarge, w!("特大 (138% + 候選字特大)")),
            ];
            for (cmd, sc, label) in items {
                let fl = MF_STRING | if font_scale == sc { MF_CHECKED } else { MF_UNCHECKED };
                let _ = AppendMenuW(font_menu, fl, cmd as usize, label);
            }
            let _ = AppendMenuW(menu, MF_POPUP, font_menu.0 as usize, w!("字體大小"));
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_TRAY_SHANJIE_SETTINGS as usize,
            w!("開啟善解設定..."),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, CMD_TRAY_EXIT as usize, w!("完全結束程式"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        cmd.0 as u32
    }
}
