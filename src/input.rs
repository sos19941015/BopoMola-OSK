use crate::layout::ModifierKind;
use crate::shanjie::read_shanjie_shift_side;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
    VK_CAPITAL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RCONTROL, VK_RIGHT, VK_RMENU, VK_RSHIFT,
    VK_RWIN, VK_SHIFT, VK_SPACE, VK_UP,
};

#[derive(Debug, Default, Clone, Copy)]
pub struct ModifierState {
    pub shift_sticky: bool,
    pub ctrl_sticky: bool,
    pub alt_sticky: bool,
    pub win_sticky: bool,
}

impl ModifierState {
    pub fn is_shift_active(&self) -> bool {
        self.shift_sticky || is_vk_down(VK_SHIFT.0)
    }

    pub fn is_ctrl_active(&self) -> bool {
        self.ctrl_sticky || is_vk_down(VK_LCONTROL.0) || is_vk_down(VK_RCONTROL.0)
    }

    pub fn is_alt_active(&self) -> bool {
        self.alt_sticky || is_vk_down(VK_MENU.0)
    }

    pub fn is_win_active(&self) -> bool {
        self.win_sticky || is_vk_down(VK_LWIN.0) || is_vk_down(VK_RWIN.0)
    }

    pub fn is_capslock_on(&self) -> bool {
        unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 }
    }

    pub fn clear_sticky(&mut self) {
        self.shift_sticky = false;
        self.ctrl_sticky = false;
        self.alt_sticky = false;
        self.win_sticky = false;
    }

    pub fn toggle(&mut self, kind: ModifierKind) {
        match kind {
            ModifierKind::Shift => self.shift_sticky = !self.shift_sticky,
            ModifierKind::Ctrl => self.ctrl_sticky = !self.ctrl_sticky,
            ModifierKind::Alt => self.alt_sticky = !self.alt_sticky,
            // Win 鍵在螢幕小鍵盤上單按就直接打開開始功能表（跟實體鍵盤與 Windows 觸控鍵盤行為一致），避免一直藍底卡住讓後續按鍵變成 Win+熱鍵！
            ModifierKind::Win => {
                send_single_tap(VK_LWIN.0);
                self.win_sticky = false;
            }
            ModifierKind::CapsLock => {
                send_single_tap(VK_CAPITAL.0);
            }
        }
    }

    /// 送出一般按鍵並自動包裹目前啟用的黏滯修飾鍵（Shift / Ctrl / Alt / Win），送出後自動解除單次黏滯
    pub fn send_key_with_modifiers(&mut self, vk: u16) {
        let mut held_mods = Vec::with_capacity(4);
        if self.shift_sticky {
            held_mods.push(VK_LSHIFT.0);
        }
        if self.ctrl_sticky {
            held_mods.push(VK_LCONTROL.0);
        }
        if self.alt_sticky {
            held_mods.push(VK_LMENU.0);
        }
        if self.win_sticky {
            held_mods.push(VK_LWIN.0);
        }

        let mut inputs = Vec::with_capacity(held_mods.len() * 2 + 2);
        for &m in &held_mods {
            inputs.push(make_key_input(m, false));
        }
        inputs.push(make_key_input(vk, false));
        inputs.push(make_key_input(vk, true));
        for &m in held_mods.iter().rev() {
            inputs.push(make_key_input(m, true));
        }

        unsafe {
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }

        self.shift_sticky = false;
        self.ctrl_sticky = false;
        self.alt_sticky = false;
        self.win_sticky = false;
    }
}

/// 單獨輕按一下 Shift，觸發 Shanjie 輸入法內建的中/英模式切換 (`ShiftToggle`)
/// 注意：`shanjie_tip.dll` 內部會在 `OnKeyDown`/`OnKeyUp` 檢查 `GetKeyState(VK_LBUTTON/VK_RBUTTON/VK_MBUTTON)` 與 `VK_CAPITAL`：
///   1. 滑鼠按鍵必須已經完全放開（否則 Shanjie 會判定為「滑鼠拖選 + Shift」而忽略中英切換！）
///   2. 若 CapsLock 開啟中，Shanjie 也會忽略單按 Shift，因此改送 `Ctrl + Space`（Windows / Shanjie 通用中英切換快捷鍵）
///   3. 自動讀取 `HKCU\Software\Shanjie` 的 `ShiftSide` 設定決定送左 Shift 或右 Shift
pub fn send_shanjie_shift_toggle() {
    let caps_on = unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 };
    if caps_on {
        let inputs = [
            make_key_input(VK_LCONTROL.0, false),
            make_key_input(VK_SPACE.0, false),
            make_key_input(VK_SPACE.0, true),
            make_key_input(VK_LCONTROL.0, true),
        ];
        unsafe {
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    } else {
        let shift_vk = if read_shanjie_shift_side() == 2 {
            VK_RSHIFT.0
        } else {
            VK_LSHIFT.0
        };
        send_single_tap(shift_vk);
    }
}

pub fn send_single_tap(vk: u16) {
    let inputs = [make_key_input(vk, false), make_key_input(vk, true)];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn is_vk_down(vk: u16) -> bool {
    unsafe { (GetKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

fn is_extended_vk(vk: u16) -> bool {
    matches!(
        VIRTUAL_KEY(vk),
        VK_UP
            | VK_DOWN
            | VK_LEFT
            | VK_RIGHT
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_INSERT
            | VK_DELETE
            | VK_LWIN
            | VK_RWIN
            | VK_RCONTROL
            | VK_RMENU
    )
}

fn make_key_input(vk: u16, key_up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 };
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if key_up {
        flags |= KEYEVENTF_KEYUP;
    }
    if is_extended_vk(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }

    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
