use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationValuePattern,
    UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
    UIA_ListItemControlTypeId, UIA_TextEditPatternId, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_ESCAPE, VK_RETURN, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, PostMessageW, GUITHREADINFO, GUI_CARETBLINKING,
    WM_APP,
};

/// 通知主視窗：wparam = 1 (偵測到可輸入框), wparam = 0 (確定離開輸入框), lparam = 目標視窗或焦點識別碼
pub const WM_AUTOPOPUP_STATE: u32 = WM_APP + 10;

/// 判斷查詢結果的三種狀態：
/// - `Editable(sig)`：明確位於可輸入文字框內 -> 立即彈出！
/// - `TransientUnknown`：UIA 暫時忙碌/逾時，或滑鼠正在螢幕小鍵盤上方準備打字 -> 保持原狀，絕不誤關！
/// - `NotEditable`：明確切換到了非輸入元素或桌面 -> 連續確認後才收起
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusProbe {
    Editable(isize),
    TransientUnknown,
    NotEditable,
}

pub fn spawn_focus_watcher(osk_hwnd: HWND) -> Receiver<(bool, isize)> {
    let (tx, rx) = mpsc::channel();
    let osk_raw = osk_hwnd.0 as isize;
    let self_pid = unsafe { GetCurrentProcessId() };

    thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: Option<IUIAutomation> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();

        let mut is_currently_open = false;
        let mut last_target_id: isize = 0;
        let mut last_active_fg: isize = 0;
        let mut non_editable_streak: u8 = 0;
        let mut was_mouse_down = false;
        let mut user_clicked_away = false;

        loop {
            let hwnd = HWND(osk_raw as *mut _);
            // 偵測使用者是否主動做了「可能讓輸入框失焦」的操作：
            //   1. 在小鍵盤以外的地方按下了滑鼠左鍵/右鍵（例如點網頁空白處、點影片）
            //   2. 按下了實體鍵盤的 Esc / Tab / Enter
            let mouse_down = (GetKeyState(0x01) as u16 & 0x8000) != 0
                || (GetKeyState(0x02) as u16 & 0x8000) != 0;
            let key_blur = (GetKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0
                || (GetKeyState(VK_TAB.0 as i32) as u16 & 0x8000) != 0
                || (GetKeyState(VK_RETURN.0 as i32) as u16 & 0x8000) != 0;
            if ((mouse_down && !was_mouse_down) || key_blur) && !is_cursor_near_osk(hwnd) {
                user_clicked_away = true;
            }
            was_mouse_down = mouse_down;

            let cur_fg = GetForegroundWindow().0 as isize;
            let probe = detect_editable_focus(hwnd, self_pid, uia.as_ref(), is_currently_open);

            match probe {
                FocusProbe::Editable(target_id) => {
                    non_editable_streak = 0;
                    user_clicked_away = false;
                    last_active_fg = cur_fg;
                    if !is_currently_open || target_id != last_target_id {
                        is_currently_open = true;
                        last_target_id = target_id;
                        let _ = tx.send((true, target_id));
                        let _ = PostMessageW(
                            hwnd,
                            WM_AUTOPOPUP_STATE,
                            windows::Win32::Foundation::WPARAM(1),
                            windows::Win32::Foundation::LPARAM(target_id),
                        );
                    }
                }
                FocusProbe::TransientUnknown => {
                    // UIA 暫時忙線、滑鼠只是滑過 YouTube 搜尋建議 / 影片縮圖（尚未點擊其他地方）、或滑鼠已移到小鍵盤上：保持開啟！
                    non_editable_streak = 0;
                }
                FocusProbe::NotEditable => {
                    if is_currently_open {
                        // 只有當「使用者真的點擊了其他非輸入區」或「前景視窗已經切換到別的視窗（如桌面/其他軟體）」時才允許收起！
                        // 這樣滑鼠從 YouTube 頂部搜尋框一路往下滑到螢幕底部小鍵盤的途中，不管經過搜尋下拉建議或影片預覽，都絕對不會誤關！
                        let fg_changed = cur_fg != 0 && cur_fg != last_active_fg;
                        if user_clicked_away || fg_changed {
                            non_editable_streak = non_editable_streak.saturating_add(1);
                            if non_editable_streak >= 2 {
                                is_currently_open = false;
                                last_target_id = 0;
                                non_editable_streak = 0;
                                user_clicked_away = false;
                                let _ = tx.send((false, 0));
                                let _ = PostMessageW(
                                    hwnd,
                                    WM_AUTOPOPUP_STATE,
                                    windows::Win32::Foundation::WPARAM(0),
                                    windows::Win32::Foundation::LPARAM(0),
                                );
                            }
                        }
                    }
                }
            }

            thread::sleep(Duration::from_millis(140));
        }

        #[allow(unreachable_code)]
        CoUninitialize();
    });

    rx
}

/// 檢查滑鼠游標是否正位於小鍵盤視窗（或其外圍 28px 緩衝區）內
/// 當使用者把滑鼠往下移準備點鍵盤打字時，絕不能把鍵盤收起來！
unsafe fn is_cursor_near_osk(osk_hwnd: HWND) -> bool {
    if !IsWindowVisible(osk_hwnd).as_bool() {
        return false;
    }
    let mut pt = POINT::default();
    let mut rc = RECT::default();
    if GetCursorPos(&mut pt).is_ok() && GetWindowRect(osk_hwnd, &mut rc).is_ok() {
        let margin = 28;
        pt.x >= rc.left - margin
            && pt.x <= rc.right + margin
            && pt.y >= rc.top - margin
            && pt.y <= rc.bottom + margin
    } else {
        false
    }
}

unsafe fn detect_editable_focus(
    osk_hwnd: HWND,
    self_pid: u32,
    uia: Option<&IUIAutomation>,
    is_currently_open: bool,
) -> FocusProbe {
    // 保護 1：只要小鍵盤目前顯示中，且滑鼠已經移到小鍵盤附近或上方要打字了，一律保持顯示！
    if is_cursor_near_osk(osk_hwnd) {
        return FocusProbe::TransientUnknown;
    }

    let fg = GetForegroundWindow();
    if fg.0.is_null() {
        return FocusProbe::TransientUnknown;
    }
    if fg == osk_hwnd {
        return FocusProbe::TransientUnknown;
    }

    let mut fg_pid: u32 = 0;
    let fg_tid = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
    if fg_pid == self_pid {
        return FocusProbe::TransientUnknown;
    }

    // 保護 2：如果目前浮在上面的是 Shanjie 自己的選字窗或提示窗，也維持開啟
    let fg_class = window_class_name(fg);
    if fg_class == "ShanjieDevCandidate" || fg_class == "ShanjieModeHint" {
        return FocusProbe::TransientUnknown;
    }
    if fg_class == "Progman" || fg_class == "WorkerW" {
        return FocusProbe::NotEditable;
    }

    // 第一層快速判定：傳統 Win32 閃爍游標或原生輸入控制項
    let mut gti = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let mut focus_hwnd = fg;
    if fg_tid != 0 && GetGUIThreadInfo(fg_tid, &mut gti).is_ok() {
        if !gti.hwndFocus.0.is_null() {
            focus_hwnd = gti.hwndFocus;
        }
        if gti.flags.contains(GUI_CARETBLINKING) && !gti.hwndCaret.0.is_null() {
            return FocusProbe::Editable(gti.hwndCaret.0 as isize);
        }

        let focus_cls = window_class_name(focus_hwnd).to_ascii_lowercase();
        if is_known_editable_win32_class(&focus_cls) {
            return FocusProbe::Editable(focus_hwnd.0 as isize);
        }
    }

    let fg_cls_lower = fg_class.to_ascii_lowercase();
    if fg_cls_lower == "consolewindowclass" || fg_cls_lower == "cascadia_hosting_window_class" {
        return FocusProbe::Editable(fg.0 as isize);
    }

    // 第二層深度判定：Windows UI Automation（Chrome / Edge / YouTube 搜尋框與下拉建議列等）
    if let Some(automation) = uia {
        match automation.GetFocusedElement() {
            Ok(el) => {
                if let Ok(pid) = el.CurrentProcessId() {
                    if pid as u32 == self_pid {
                        return FocusProbe::TransientUnknown;
                    }
                }
                if is_uia_element_editable(&el, automation, is_currently_open) {
                    let target_sig = uia_element_signature(&el, focus_hwnd);
                    return FocusProbe::Editable(target_sig);
                }
                // 明確拿到了某個非輸入的 UI 元素（例如使用者點了影片縮圖、網頁空白處或按鈕）
                return FocusProbe::NotEditable;
            }
            Err(_) => {
                // 關鍵修正！Chrome / YouTube 在滑鼠移動經過影片預覽或搜尋下拉建議展開時，
                // UIA COM 查詢常會短暫回傳 Err（忙碌或焦點轉換中）。這時絕不能當成「離開輸入框」！
                return FocusProbe::TransientUnknown;
            }
        }
    }

    FocusProbe::NotEditable
}

fn is_known_editable_win32_class(cls_lower: &str) -> bool {
    cls_lower == "edit"
        || cls_lower.starts_with("richedit")
        || cls_lower.contains("richeditd2dpt")
        || cls_lower == "scintilla"
        || cls_lower == "consolewindowclass"
}

unsafe fn is_uia_element_editable(
    el: &IUIAutomationElement,
    uia: &IUIAutomation,
    is_currently_open: bool,
) -> bool {
    if check_single_uia_element(el) {
        return true;
    }

    // 當鍵盤已經因為搜尋框開啟，而滑鼠往下移經過搜尋自動完成建議清單 (ListItem) 時，
    // YouTube 的 `aria-activedescendant` 會把 UIA 焦點暫時指到建議項目 (ListItem) 上，但真實游標仍在搜尋框內！
    if is_currently_open {
        if let Ok(ct) = el.CurrentControlType() {
            if ct == UIA_ListItemControlTypeId {
                return true;
            }
        }
    }

    // 往父層追 2 層確認是否包在搜尋 ComboBox / Edit 裡
    if let Ok(walker) = uia.ControlViewWalker() {
        let mut cur = el.clone();
        for _ in 0..2 {
            let Ok(parent) = walker.GetParentElement(&cur) else {
                break;
            };
            let pt = parent.CurrentControlType().unwrap_or_default();
            if pt == UIA_EditControlTypeId || pt == UIA_ComboBoxControlTypeId {
                if check_single_uia_element(&parent) {
                    return true;
                }
            }
            cur = parent;
        }
    }

    false
}

unsafe fn check_single_uia_element(el: &IUIAutomationElement) -> bool {
    if let Ok(enabled) = el.CurrentIsEnabled() {
        if !enabled.as_bool() {
            return false;
        }
    }

    let ctrl_type = el.CurrentControlType().unwrap_or_default();
    let cls_name = el
        .CurrentClassName()
        .map(|b| b.to_string().to_ascii_lowercase())
        .unwrap_or_default();

    // 1. 標準文字輸入框 (Edit ControlType：包含 YouTube / Google 網頁 <input>、WinUI/WPF TextBox)
    if ctrl_type == UIA_EditControlTypeId {
        if let Ok(vp) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            if let Ok(ro) = vp.CurrentIsReadOnly() {
                return !ro.as_bool();
            }
        }
        return true;
    }

    // 2. 支援 TextEditPattern（現代瀏覽器輸入框與富文本編輯器）
    if el.GetCurrentPattern(UIA_TextEditPatternId).is_ok() {
        if ctrl_type == UIA_DocumentControlTypeId {
            if let Ok(vp) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                if let Ok(ro) = vp.CurrentIsReadOnly() {
                    return !ro.as_bool();
                }
            }
            if cls_name.contains("edit")
                || cls_name.contains("text")
                || cls_name.contains("scintilla")
                || cls_name.contains("monaco")
            {
                return true;
            }
        } else {
            return true;
        }
    }

    // 3. 可輸入文字的搜尋框 ComboBox（YouTube / Google 的 ARIA role="combobox" 搜尋框常被報成 ComboBox！）
    if ctrl_type == UIA_ComboBoxControlTypeId {
        if let Ok(vp) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            if let Ok(ro) = vp.CurrentIsReadOnly() {
                return !ro.as_bool();
            }
        }
        // 某些網頁 ARIA combobox 沒有掛 ValuePattern，只要沒有被標為唯讀且有鍵盤焦點就視為搜尋框
        if el.GetCurrentPattern(UIA_TextPatternId).is_ok() {
            return true;
        }
    }

    // 4. Document 類型（新版記事本、網頁 <textarea> / contenteditable 留言框）
    if ctrl_type == UIA_DocumentControlTypeId {
        if let Ok(vp) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            if let Ok(ro) = vp.CurrentIsReadOnly() {
                if !ro.as_bool() {
                    return true;
                }
            }
        }
        if cls_name.contains("richedit")
            || cls_name.contains("notepad")
            || cls_name.contains("texteditor")
            || cls_name.contains("termcontrol")
            || cls_name.contains("wpf")
        {
            return true;
        }
    }

    // 5. 其他同時具備可寫入 ValuePattern 與 TextPattern 的自訂輸入框
    if el.GetCurrentPattern(UIA_TextPatternId).is_ok() {
        if let Ok(vp) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            if let Ok(ro) = vp.CurrentIsReadOnly() {
                if !ro.as_bool() {
                    return true;
                }
            }
        }
    }

    false
}

unsafe fn uia_element_signature(el: &IUIAutomationElement, fallback_hwnd: HWND) -> isize {
    // 注意：不要把 CurrentBoundingRectangle 的座標混進 signature！
    // 因為網頁捲動或 YouTube 搜尋框展開動畫會改變座標，若混入座標會導致同一輸入框一直變換 ID
    if let Ok(h) = el.CurrentNativeWindowHandle() {
        if !h.0.is_null() {
            return h.0 as isize;
        }
    }
    let mut hash: u64 = (fallback_hwnd.0 as usize) as u64;
    if let Ok(id) = el.CurrentAutomationId() {
        for b in id.as_wide() {
            hash = hash.wrapping_mul(131).wrapping_add(*b as u64);
        }
    }
    (hash as isize).max(1)
}

unsafe fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = GetClassNameW(hwnd, &mut buf);
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}
