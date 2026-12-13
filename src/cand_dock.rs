use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::UI::Accessibility::{
    SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowRect, IsWindowVisible, SetWindowPos,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, HWND_TOPMOST, OBJID_WINDOW, SWP_NOACTIVATE,
    SWP_NOSIZE, WINEVENT_OUTOFCONTEXT,
};

static OSK_HWND_RAW: AtomicIsize = AtomicIsize::new(0);
static SLOT_HEIGHT_DIP: AtomicU32 = AtomicU32::new(50);

pub fn set_dock_slot_height_dip(h: f32) {
    SLOT_HEIGHT_DIP.store(h.round() as u32, Ordering::Relaxed);
}

pub struct CandidateDockHook {
    hook: HWINEVENTHOOK,
}

impl CandidateDockHook {
    /// 註冊全系統輕量級 WinEventHook：
    /// 只要 `shanjie_tip.dll` 在任何對話框準備彈出或移動 `ShanjieDevCandidate`（候選字窗）或 `ShanjieModeHint`（中英提示），
    /// 會在 0 毫秒內直接把它吸過來停駐在「善解螢幕鍵盤」上！
    /// 優點：
    ///   1. 候選字不再出現在遠處的對話框裡，視線不用上下來回跳！
    ///   2. 100% 保留 Shanjie 原生 Direct2D 候選字渲染、滑鼠直接點擊選字、滾輪翻頁功能！
    pub fn install(osk_hwnd: HWND) -> Self {
        OSK_HWND_RAW.store(osk_hwnd.0 as isize, Ordering::SeqCst);
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        Self { hook }
    }
}

impl Drop for CandidateDockHook {
    fn drop(&mut self) {
        if !self.hook.is_invalid() {
            unsafe {
                let _ = UnhookWinEvent(self.hook);
            }
        }
        OSK_HWND_RAW.store(0, Ordering::SeqCst);
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if id_object != OBJID_WINDOW.0 || hwnd.0.is_null() {
        return;
    }
    if event != EVENT_OBJECT_SHOW && event != EVENT_OBJECT_LOCATIONCHANGE {
        return;
    }

    let osk_raw = OSK_HWND_RAW.load(Ordering::Relaxed);
    if osk_raw == 0 {
        return;
    }
    let osk_hwnd = HWND(osk_raw as *mut _);
    if !IsWindowVisible(osk_hwnd).as_bool() {
        return;
    }

    dock_if_shanjie_popup(osk_hwnd, hwnd);
}

/// 當螢幕鍵盤本身被拖曳或縮放時，主動把目前可見的 Shanjie 候選字窗一起帶過來
pub fn sync_all_shanjie_popups(osk_hwnd: HWND) {
    unsafe {
        if !IsWindowVisible(osk_hwnd).as_bool() {
            return;
        }
        let _ = EnumWindows(Some(enum_wnd_cb), LPARAM(osk_hwnd.0 as isize));
    }
}

unsafe extern "system" fn enum_wnd_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd).as_bool() {
        let osk_hwnd = HWND(lparam.0 as *mut _);
        dock_if_shanjie_popup(osk_hwnd, hwnd);
    }
    BOOL(1)
}

unsafe fn dock_if_shanjie_popup(osk_hwnd: HWND, target_hwnd: HWND) {
    let mut cls_buf = [0u16; 32];
    let len = GetClassNameW(target_hwnd, &mut cls_buf);
    if len <= 0 {
        return;
    }
    let cls = &cls_buf[..len as usize];

    let is_cand = is_shanjie_cand_class(cls);
    let is_hint = !is_cand && is_shanjie_hint_class(cls);
    if !is_cand && !is_hint {
        return;
    }

    let mut osk_rc = RECT::default();
    let mut pop_rc = RECT::default();
    if GetWindowRect(osk_hwnd, &mut osk_rc).is_err() || GetWindowRect(target_hwnd, &mut pop_rc).is_err() {
        return;
    }

    let pop_w = (pop_rc.right - pop_rc.left).max(1);
    let pop_h = (pop_rc.bottom - pop_rc.top).max(1);
    if pop_w <= 2 && pop_h <= 2 {
        return;
    }

    // 停駐座標計算（對齊螢幕鍵盤面板內嵌的「候選字槽」：top = 36 DIP, height = 50 DIP）：
    // 螢幕鍵盤開啟時已自動將 Shanjie 切換為橫排候選字，橫條候選窗會完美嵌在「候選字區」槽內！
    let dpi = GetDpiForWindow(osk_hwnd) as f32;
    let scale = if dpi > 0.0 { dpi / 96.0 } else { 1.0 };
    let slot_dip = SLOT_HEIGHT_DIP.load(Ordering::Relaxed).max(40) as f32;
    let slot_left = osk_rc.left + (10.0 * scale).round() as i32;
    let slot_top = osk_rc.top + (36.0 * scale).round() as i32;
    let slot_h = (slot_dip * scale).round() as i32;

    let (dest_x, dest_y) = if is_cand {
        let y = if pop_h <= slot_h + (8.0 * scale).round() as i32 {
            slot_top + (slot_h - pop_h) / 2
        } else {
            // 備援：若仍為超高直排候選窗，貼齊候選槽底部往上展開
            (slot_top + slot_h - pop_h).max(4)
        };
        (slot_left, y)
    } else {
        let osk_w = osk_rc.right - osk_rc.left;
        let x = osk_rc.left + (osk_w - pop_w) / 2;
        let y = slot_top + (slot_h - pop_h) / 2;
        (x, y)
    };

    // 若已經在目標停駐座標，不重複呼叫 SetWindowPos（避免無窮遞迴觸發 EVENT_OBJECT_LOCATIONCHANGE！）
    if (pop_rc.left - dest_x).abs() <= 1 && (pop_rc.top - dest_y).abs() <= 1 {
        return;
    }

    let _ = SetWindowPos(
        target_hwnd,
        HWND_TOPMOST,
        dest_x,
        dest_y,
        0,
        0,
        SWP_NOSIZE | SWP_NOACTIVATE,
    );
}

/// 前向相容模糊比對：除了目前的 `ShanjieDevCandidate`，若未來上游更新拿掉 `Dev` 改叫 `ShanjieCandidate` 等也能自動匹配！
fn is_shanjie_cand_class(utf16: &[u16]) -> bool {
    starts_with_ascii_ci(utf16, b"shanjie") && contains_ascii_ci(utf16, b"cand")
}

fn is_shanjie_hint_class(utf16: &[u16]) -> bool {
    starts_with_ascii_ci(utf16, b"shanjie")
        && (contains_ascii_ci(utf16, b"hint") || contains_ascii_ci(utf16, b"mode"))
}

fn to_lower_ascii(u: u16) -> u8 {
    if u <= 0x7F {
        (u as u8).to_ascii_lowercase()
    } else {
        0
    }
}

fn starts_with_ascii_ci(utf16: &[u16], prefix_lower: &[u8]) -> bool {
    utf16.len() >= prefix_lower.len()
        && utf16
            .iter()
            .zip(prefix_lower.iter())
            .all(|(&u, &p)| to_lower_ascii(u) == p)
}

fn contains_ascii_ci(utf16: &[u16], needle_lower: &[u8]) -> bool {
    utf16
        .windows(needle_lower.len())
        .any(|w| w.iter().zip(needle_lower.iter()).all(|(&u, &n)| to_lower_ascii(u) == n))
}
