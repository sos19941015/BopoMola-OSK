use crate::shanjie::{FontScale, LegendMode};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    /// 標準虛擬鍵碼（透過 SendInput 送給 Windows TSF / shanjie_tip.dll）
    VirtualKey(u16),
    /// 修飾鍵（支援單點黏滯 Sticky 與雙擊鎖定，方便滑鼠單手輸入組合鍵或大寫）
    Modifier(ModifierKind),
    /// 送出單一下 Left Shift（觸發 Shanjie 預設的中/英切換）
    ToggleShanjieImeMode,
    /// 切換鍵盤表面刻字（標準注音 / 倚天 / 小鶴雙拼 / 拼音）
    CycleLegendMode,
    /// 開啟 Shanjie 設定（shanjie-settings.exe）
    OpenShanjieSettings,
    /// 關閉螢幕小鍵盤
    CloseApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModifierKind {
    Shift,
    Ctrl,
    Alt,
    Win,
    CapsLock,
}

#[derive(Debug, Clone)]
pub struct KeyDef {
    pub primary: &'static str,
    pub shifted: &'static str,
    pub zhuyin_std: &'static str,
    pub zhuyin_eten: &'static str,
    pub flypy: &'static str,
    pub width_units: f32,
    pub action: KeyAction,
    pub repeatable: bool,
    pub is_special: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl RectF {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

#[derive(Debug, Clone)]
pub struct KeyCell {
    pub def: KeyDef,
    pub rect: RectF,
}

impl KeyDef {
    const fn char_key(
        primary: &'static str,
        shifted: &'static str,
        zhuyin_std: &'static str,
        zhuyin_eten: &'static str,
        flypy: &'static str,
        vk: VIRTUAL_KEY,
    ) -> Self {
        Self {
            primary,
            shifted,
            zhuyin_std,
            zhuyin_eten,
            flypy,
            width_units: 1.0,
            action: KeyAction::VirtualKey(vk.0),
            repeatable: true,
            is_special: false,
        }
    }

    const fn func_key(label: &'static str, width_units: f32, vk: VIRTUAL_KEY, repeatable: bool) -> Self {
        Self {
            primary: label,
            shifted: label,
            zhuyin_std: "",
            zhuyin_eten: "",
            flypy: "",
            width_units,
            action: KeyAction::VirtualKey(vk.0),
            repeatable,
            is_special: true,
        }
    }

    const fn mod_key(label: &'static str, width_units: f32, kind: ModifierKind) -> Self {
        Self {
            primary: label,
            shifted: label,
            zhuyin_std: "",
            zhuyin_eten: "",
            flypy: "",
            width_units,
            action: KeyAction::Modifier(kind),
            repeatable: false,
            is_special: true,
        }
    }

    pub fn sub_legend(&self, mode: LegendMode) -> &'static str {
        match mode {
            LegendMode::ZhuyinStandard => self.zhuyin_std,
            LegendMode::ZhuyinEten => self.zhuyin_eten,
            LegendMode::ShuangpinFlypy => self.flypy,
            LegendMode::PinyinAscii => "",
        }
    }
}

/// 建立完整 5 列主鍵區配列（含數字選字列 1~0、完整 41 鍵注音符號區、方向翻頁選字鍵）
pub fn build_rows() -> Vec<Vec<KeyDef>> {
    let row0 = vec![
        KeyDef::func_key("Esc", 1.0, VK_ESCAPE, false),
        KeyDef::char_key("1", "!", "ㄅ", "!", "1", VK_1),
        KeyDef::char_key("2", "@", "ㄉ", "2", "2", VK_2),
        KeyDef::char_key("3", "#", "ˇ", "ˇ", "3", VK_3),
        KeyDef::char_key("4", "$", "ˋ", "ˋ", "4", VK_4),
        KeyDef::char_key("5", "%", "ㄓ", "ˊ", "5", VK_5),
        KeyDef::char_key("6", "^", "ˊ", "^", "6", VK_6),
        KeyDef::char_key("7", "&", "˙", "˙", "7", VK_7),
        KeyDef::char_key("8", "*", "ㄚ", "8", "8", VK_8),
        KeyDef::char_key("9", "(", "ㄞ", "9", "9", VK_9),
        KeyDef::char_key("0", ")", "ㄢ", "0", "0", VK_0),
        KeyDef::char_key("-", "_", "ㄦ", "ㄦ", "-", VK_OEM_MINUS),
        KeyDef::char_key("=", "+", "", "=", "=", VK_OEM_PLUS),
        KeyDef::func_key("⌫ Back", 1.8, VK_BACK, true),
    ];

    let row1 = vec![
        KeyDef::func_key("Tab", 1.4, VK_TAB, true),
        KeyDef::char_key("Q", "Q", "ㄆ", "EI", "iu", VK_Q),
        KeyDef::char_key("W", "W", "ㄊ", "ㄝ", "ei", VK_W),
        KeyDef::char_key("E", "E", "ㄍ", "ㄜ", "e", VK_E),
        KeyDef::char_key("R", "R", "ㄐ", "ㄖ", "uan", VK_R),
        KeyDef::char_key("T", "T", "ㄔ", "ㄊ", "ue", VK_T),
        KeyDef::char_key("Y", "Y", "ㄗ", "ㅛ", "un", VK_Y),
        KeyDef::char_key("U", "U", "ㄧ", "ㄩ", "sh·u", VK_U),
        KeyDef::char_key("I", "I", "ㄛ", "ㄧ", "ch·i", VK_I),
        KeyDef::char_key("O", "O", "ㄟ", "ㄛ", "uo·o", VK_O),
        KeyDef::char_key("P", "P", "ㄣ", "ㄆ", "ie", VK_P),
        KeyDef::char_key("[", "{", "「", "「", "", VK_OEM_4),
        KeyDef::char_key("]", "}", "」", "」", "", VK_OEM_6),
        KeyDef {
            width_units: 1.4,
            ..KeyDef::char_key("\\", "|", "、", "、", "", VK_OEM_5)
        },
    ];

    let mut row1_fixed = row1;
    // 修正倚天 41 鍵注音字根對照：Q=ㄟ, Y=ㅕ/ㄡ 等標準倚天配置
    row1_fixed[1].zhuyin_eten = "ㄟ";
    row1_fixed[6].zhuyin_eten = "ㄡ";

    let row2 = vec![
        KeyDef::mod_key("Caps", 1.7, ModifierKind::CapsLock),
        KeyDef::char_key("A", "A", "ㄇ", "ㄚ", "a", VK_A),
        KeyDef::char_key("S", "S", "ㄋ", "ㄙ", "ong", VK_S),
        KeyDef::char_key("D", "D", "ㄎ", "ㄉ", "ai", VK_D),
        KeyDef::char_key("F", "F", "ㄑ", "ㄈ", "en", VK_F),
        KeyDef::char_key("G", "G", "ㄕ", "ㄍ", "eng", VK_G),
        KeyDef::char_key("H", "H", "ㄘ", "ㄏ", "ang", VK_H),
        KeyDef::char_key("J", "J", "ㄨ", "ㄐ", "an", VK_J),
        KeyDef::char_key("K", "K", "ㄜ", "ㄎ", "uai·ing", VK_K),
        KeyDef::char_key("L", "L", "ㄠ", "ㄌ", "uang", VK_L),
        KeyDef::char_key(";", ":", "ㄤ", "ㄤ", "", VK_OEM_1),
        KeyDef::char_key("'", "\"", "、", "ㄣ", "", VK_OEM_7),
        KeyDef::func_key("⏎ Enter", 2.1, VK_RETURN, false),
    ];

    let row3 = vec![
        KeyDef::mod_key("⇧ Shift", 2.1, ModifierKind::Shift),
        KeyDef::char_key("Z", "Z", "ㄈ", "ㄞ", "ou", VK_Z),
        KeyDef::char_key("X", "X", "ㄌ", "ㄨ", "ia·ua", VK_X),
        KeyDef::char_key("C", "C", "ㄏ", "ㄒ", "ao", VK_C),
        KeyDef::char_key("V", "V", "ㄒ", "ㄑ", "zh·ui", VK_V),
        KeyDef::char_key("B", "B", "ㄖ", "ㄅ", "in", VK_B),
        KeyDef::char_key("N", "N", "ㄙ", "ㄋ", "iao", VK_N),
        KeyDef::char_key("M", "M", "ㄩ", "ㄇ", "ian", VK_M),
        KeyDef::char_key(",", "<", "ㄝ", "ㄓ", "", VK_OEM_COMMA),
        KeyDef::char_key(".", ">", "ㄡ", "ㄔ", "", VK_OEM_PERIOD),
        KeyDef::char_key("/", "?", "ㄥ", "ㄕ", "", VK_OEM_2),
        KeyDef::func_key("↑", 1.0, VK_UP, true),
        KeyDef::func_key("Del", 1.7, VK_DELETE, true),
    ];

    let row4 = vec![
        KeyDef::mod_key("Ctrl", 1.3, ModifierKind::Ctrl),
        KeyDef::mod_key("Win", 1.1, ModifierKind::Win),
        KeyDef::mod_key("Alt", 1.2, ModifierKind::Alt),
        KeyDef {
            primary: "中/英",
            shifted: "中/英",
            zhuyin_std: "Shift",
            zhuyin_eten: "Shift",
            flypy: "Shift",
            width_units: 1.4,
            action: KeyAction::ToggleShanjieImeMode,
            repeatable: false,
            is_special: true,
        },
        KeyDef {
            primary: "Space",
            shifted: "Space",
            zhuyin_std: "一聲 / 選字",
            zhuyin_eten: "一聲 / 選字",
            flypy: "選字",
            width_units: 4.8,
            action: KeyAction::VirtualKey(VK_SPACE.0),
            repeatable: true,
            is_special: false,
        },
        KeyDef::char_key("`", "~", "～", "ㄗ", "", VK_OEM_3),
        KeyDef::func_key("PgUp", 1.0, VK_PRIOR, true),
        KeyDef::func_key("PgDn", 1.0, VK_NEXT, true),
        KeyDef::func_key("←", 1.0, VK_LEFT, true),
        KeyDef::func_key("↓", 1.0, VK_DOWN, true),
        KeyDef::func_key("→", 1.0, VK_RIGHT, true),
    ];

    vec![row0, row1_fixed, row2, row3, row4]
}

/// 計算整個視窗內的頂部工具列按鈕與所有鍵盤按鍵的幾何位置（使用邏輯 DIP 座標，自動支援高 DPI 縮放）
pub struct ComputedLayout {
    pub header_height: f32,
    pub cand_dock_rect: RectF,
    pub auto_btn: RectF,
    pub font_btn: RectF,
    pub mode_btn: RectF,
    pub ime_btn: RectF,
    pub settings_btn: RectF,
    pub close_btn: RectF,
    pub keys: Vec<KeyCell>,
}

pub fn compute_geometry(
    width_dip: f32,
    height_dip: f32,
    rows: &[Vec<KeyDef>],
    font_scale: FontScale,
) -> ComputedLayout {
    let pad = 8.0_f32;
    let gap = 5.0_f32;
    let header_height = 34.0_f32;
    let cand_bar_h = font_scale.cand_bar_height();

    // 右上角控制按鈕：自動彈出 | 字體大小 | 中/英 | 刻字切換 | 善解設定 | 收起(▾)
    let btn_top = 5.0;
    let btn_bottom = header_height - 3.0;
    let close_w = 34.0;
    let close_btn = RectF {
        left: width_dip - pad - close_w,
        top: btn_top,
        right: width_dip - pad,
        bottom: btn_bottom,
    };

    let set_w = 82.0;
    let settings_btn = RectF {
        left: close_btn.left - 5.0 - set_w,
        top: btn_top,
        right: close_btn.left - 5.0,
        bottom: btn_bottom,
    };

    let mode_w = 88.0;
    let mode_btn = RectF {
        left: settings_btn.left - 5.0 - mode_w,
        top: btn_top,
        right: settings_btn.left - 5.0,
        bottom: btn_bottom,
    };

    let ime_w = 64.0;
    let ime_btn = RectF {
        left: mode_btn.left - 5.0 - ime_w,
        top: btn_top,
        right: mode_btn.left - 5.0,
        bottom: btn_bottom,
    };

    let font_w = 78.0;
    let font_btn = RectF {
        left: ime_btn.left - 5.0 - font_w,
        top: btn_top,
        right: ime_btn.left - 5.0,
        bottom: btn_bottom,
    };

    let auto_w = 84.0;
    let auto_btn = RectF {
        left: font_btn.left - 5.0 - auto_w,
        top: btn_top,
        right: font_btn.left - 5.0,
        bottom: btn_bottom,
    };

    let cand_dock_rect = RectF {
        left: pad,
        top: header_height + 2.0,
        right: width_dip - pad,
        bottom: header_height + 2.0 + cand_bar_h,
    };

    let kb_top = cand_dock_rect.bottom + 6.0;
    let kb_height = (height_dip - kb_top - pad).max(100.0);
    let row_count = rows.len() as f32;
    let row_h = (kb_height - gap * (row_count - 1.0)) / row_count;
    let avail_w = (width_dip - pad * 2.0).max(200.0);

    let mut keys = Vec::with_capacity(75);
    for (r_idx, row) in rows.iter().enumerate() {
        let total_units: f32 = row.iter().map(|k| k.width_units).sum();
        let total_gaps = gap * (row.len().saturating_sub(1) as f32);
        let unit_w = (avail_w - total_gaps) / total_units.max(1.0);
        let y0 = kb_top + (r_idx as f32) * (row_h + gap);
        let y1 = y0 + row_h;

        let mut cur_x = pad;
        for (k_idx, def) in row.iter().enumerate() {
            let kw = if k_idx + 1 == row.len() {
                (width_dip - pad - cur_x).max(12.0)
            } else {
                def.width_units * unit_w
            };
            keys.push(KeyCell {
                def: def.clone(),
                rect: RectF {
                    left: cur_x,
                    top: y0,
                    right: cur_x + kw,
                    bottom: y1,
                },
            });
            cur_x += kw + gap;
        }
    }

    ComputedLayout {
        header_height,
        cand_dock_rect,
        auto_btn,
        font_btn,
        mode_btn,
        ime_btn,
        settings_btn,
        close_btn,
        keys,
    }
}
