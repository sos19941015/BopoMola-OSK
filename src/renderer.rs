use crate::input::ModifierState;
use crate::layout::{ComputedLayout, KeyAction, ModifierKind, RectF};
use crate::shanjie::{FontScale, LegendMode};
use windows::core::{w, Result};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_FAR, DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverTarget {
    None,
    Key(usize),
    AutoBtn,
    FontBtn,
    ModeBtn,
    ImeBtn,
    SettingsBtn,
    CloseBtn,
}

struct ThemePalette {
    bg: D2D1_COLOR_F,
    header_text: D2D1_COLOR_F,
    sub_text: D2D1_COLOR_F,
    key_bg: D2D1_COLOR_F,
    key_special_bg: D2D1_COLOR_F,
    key_hover_bg: D2D1_COLOR_F,
    key_pressed_bg: D2D1_COLOR_F,
    key_active_bg: D2D1_COLOR_F,
    key_border: D2D1_COLOR_F,
    text_primary: D2D1_COLOR_F,
    text_legend: D2D1_COLOR_F,
    text_active: D2D1_COLOR_F,
    close_hover: D2D1_COLOR_F,
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (r as f32) / 255.0,
        g: (g as f32) / 255.0,
        b: (b as f32) / 255.0,
        a,
    }
}

impl ThemePalette {
    fn dark() -> Self {
        Self {
            bg: rgba(26, 27, 31, 1.0),
            header_text: rgba(235, 238, 245, 1.0),
            sub_text: rgba(152, 160, 175, 1.0),
            key_bg: rgba(45, 48, 56, 1.0),
            key_special_bg: rgba(36, 38, 45, 1.0),
            key_hover_bg: rgba(62, 67, 79, 1.0),
            key_pressed_bg: rgba(82, 139, 255, 1.0),
            key_active_bg: rgba(59, 118, 246, 1.0),
            key_border: rgba(68, 73, 86, 1.0),
            text_primary: rgba(242, 244, 248, 1.0),
            text_legend: rgba(116, 185, 255, 1.0),
            text_active: rgba(255, 255, 255, 1.0),
            close_hover: rgba(215, 58, 73, 1.0),
        }
    }

    fn light() -> Self {
        Self {
            bg: rgba(243, 245, 249, 1.0),
            header_text: rgba(28, 32, 38, 1.0),
            sub_text: rgba(95, 104, 118, 1.0),
            key_bg: rgba(255, 255, 255, 1.0),
            key_special_bg: rgba(231, 235, 242, 1.0),
            key_hover_bg: rgba(219, 227, 240, 1.0),
            key_pressed_bg: rgba(37, 99, 235, 1.0),
            key_active_bg: rgba(59, 130, 246, 1.0),
            key_border: rgba(206, 213, 224, 1.0),
            text_primary: rgba(25, 28, 34, 1.0),
            text_legend: rgba(29, 111, 216, 1.0),
            text_active: rgba(255, 255, 255, 1.0),
            close_hover: rgba(220, 53, 69, 1.0),
        }
    }
}

pub struct D2DRenderer {
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    target: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    fmt_title: IDWriteTextFormat,
    fmt_btn: IDWriteTextFormat,
    fmt_key_center: IDWriteTextFormat,
    fmt_key_top_left: IDWriteTextFormat,
    fmt_key_bottom_right: IDWriteTextFormat,
    applied_scale: FontScale,
}

impl D2DRenderer {
    pub fn new(initial_scale: FontScale) -> Result<Self> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite_factory: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let font = w!("Microsoft JhengHei UI");

            let fmt_title = dwrite_factory.CreateTextFormat(
                font,
                None,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                13.5,
                w!("zh-TW"),
            )?;
            fmt_title.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt_title.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;

            let fmt_btn = dwrite_factory.CreateTextFormat(
                font,
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                12.0,
                w!("zh-TW"),
            )?;
            fmt_btn.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt_btn.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;

            let (fmt_key_center, fmt_key_top_left, fmt_key_bottom_right) =
                Self::create_key_formats(&dwrite_factory, initial_scale)?;

            Ok(Self {
                d2d_factory,
                dwrite_factory,
                target: None,
                brush: None,
                fmt_title,
                fmt_btn,
                fmt_key_center,
                fmt_key_top_left,
                fmt_key_bottom_right,
                applied_scale: initial_scale,
            })
        }
    }

    unsafe fn create_key_formats(
        dwrite_factory: &IDWriteFactory,
        scale: FontScale,
    ) -> Result<(IDWriteTextFormat, IDWriteTextFormat, IDWriteTextFormat)> {
        let font = w!("Microsoft JhengHei UI");
        let k = scale.factor();

        let fmt_key_center = dwrite_factory.CreateTextFormat(
            font,
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            14.5 * k,
            w!("zh-TW"),
        )?;
        fmt_key_center.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt_key_center.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;

        let fmt_key_top_left = dwrite_factory.CreateTextFormat(
            font,
            None,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.5 * k,
            w!("zh-TW"),
        )?;
        fmt_key_top_left.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
        fmt_key_top_left.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;

        let fmt_key_bottom_right = dwrite_factory.CreateTextFormat(
            font,
            None,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            14.8 * k,
            w!("zh-TW"),
        )?;
        fmt_key_bottom_right.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_FAR)?;
        fmt_key_bottom_right.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;

        Ok((fmt_key_center, fmt_key_top_left, fmt_key_bottom_right))
    }

    pub fn set_font_scale(&mut self, scale: FontScale) {
        if self.applied_scale == scale {
            return;
        }
        unsafe {
            if let Ok((c, tl, br)) = Self::create_key_formats(&self.dwrite_factory, scale) {
                self.fmt_key_center = c;
                self.fmt_key_top_left = tl;
                self.fmt_key_bottom_right = br;
                self.applied_scale = scale;
            }
        }
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: f32) {
        if let Some(rt) = &self.target {
            unsafe {
                let _ = rt.Resize(&D2D_SIZE_U {
                    width: width_px.max(1),
                    height: height_px.max(1),
                });
                rt.SetDpi(dpi, dpi);
            }
        }
    }

    fn ensure_target(&mut self, hwnd: HWND, width_px: u32, height_px: u32, dpi: f32) -> Result<()> {
        if self.target.is_none() {
            unsafe {
                let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    dpiX: dpi,
                    dpiY: dpi,
                    ..Default::default()
                };
                let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: D2D_SIZE_U {
                        width: width_px.max(1),
                        height: height_px.max(1),
                    },
                    presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                };
                let rt = self
                    .d2d_factory
                    .CreateHwndRenderTarget(&rt_props, &hwnd_props)?;
                let brush = rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None)?;
                self.target = Some(rt);
                self.brush = Some(brush);
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi: f32,
        dark_mode: bool,
        auto_popup: bool,
        font_scale: FontScale,
        legend_mode: LegendMode,
        layout: &ComputedLayout,
        mods: &ModifierState,
        hover: HoverTarget,
        pressed: HoverTarget,
    ) -> Result<()> {
        self.set_font_scale(font_scale);
        self.ensure_target(hwnd, width_px, height_px, dpi)?;
        let palette = if dark_mode {
            ThemePalette::dark()
        } else {
            ThemePalette::light()
        };

        let rt = self.target.as_ref().unwrap().clone();
        let brush = self.brush.as_ref().unwrap().clone();

        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&palette.bg));

            // 1. 頂部標題與狀態列（可拖曳區）
            let title_rect = D2D_RECT_F {
                left: 12.0,
                top: 2.0,
                right: (layout.auto_btn.left - 8.0).max(16.0),
                bottom: layout.header_height,
            };
            draw_str(
                &rt,
                &brush,
                &self.fmt_title,
                "善解螢幕鍵盤",
                title_rect,
                palette.header_text,
            );

            // 1b. 內嵌候選字停駐列（Shanjie 候選字窗與中英提示會直接吸附在這條面板上，不再出現在對話框裡）
            let dock_rr = to_rounded(layout.cand_dock_rect, 6.0);
            brush.SetColor(&palette.key_special_bg);
            rt.FillRoundedRectangle(&dock_rr, &brush);
            brush.SetColor(&palette.key_border);
            rt.DrawRoundedRectangle(&dock_rr, &brush, 1.0, None);
            draw_str(
                &rt,
                &brush,
                &self.fmt_btn,
                "候選字區",
                D2D_RECT_F {
                    left: layout.cand_dock_rect.right - 72.0,
                    top: layout.cand_dock_rect.top,
                    right: layout.cand_dock_rect.right - 8.0,
                    bottom: layout.cand_dock_rect.bottom,
                },
                palette.sub_text,
            );

            // 2. 右上角工具列按鈕
            let auto_label = if auto_popup {
                "⚡ 自動彈出"
            } else {
                "📌 固定顯示"
            };
            self.draw_toolbar_btn(
                &rt,
                &brush,
                layout.auto_btn,
                auto_label,
                hover == HoverTarget::AutoBtn,
                pressed == HoverTarget::AutoBtn || auto_popup,
                false,
                &palette,
            );
            self.draw_toolbar_btn(
                &rt,
                &brush,
                layout.font_btn,
                font_scale.toolbar_label(),
                hover == HoverTarget::FontBtn,
                pressed == HoverTarget::FontBtn,
                false,
                &palette,
            );
            self.draw_toolbar_btn(
                &rt,
                &brush,
                layout.ime_btn,
                "中 / 英",
                hover == HoverTarget::ImeBtn,
                pressed == HoverTarget::ImeBtn,
                false,
                &palette,
            );
            self.draw_toolbar_btn(
                &rt,
                &brush,
                layout.mode_btn,
                legend_mode.label(),
                hover == HoverTarget::ModeBtn,
                pressed == HoverTarget::ModeBtn,
                false,
                &palette,
            );
            self.draw_toolbar_btn(
                &rt,
                &brush,
                layout.settings_btn,
                "⚙ 善解設定",
                hover == HoverTarget::SettingsBtn,
                pressed == HoverTarget::SettingsBtn,
                false,
                &palette,
            );
            // 像 Android 鍵盤右下角的「▾ 收起鍵」：點擊收起至背景待命，點下一個輸入框時再自動跳出
            self.draw_toolbar_btn(
                &rt,
                &brush,
                layout.close_btn,
                "▾",
                hover == HoverTarget::CloseBtn,
                pressed == HoverTarget::CloseBtn,
                false,
                &palette,
            );

            // 3. 繪製所有按鍵
            let shift_on = mods.is_shift_active();
            let caps_on = mods.is_capslock_on();

            for (idx, cell) in layout.keys.iter().enumerate() {
                let is_hover = hover == HoverTarget::Key(idx);
                let is_press = pressed == HoverTarget::Key(idx);
                let is_mod_active = match cell.def.action {
                    KeyAction::Modifier(ModifierKind::Shift) => shift_on,
                    KeyAction::Modifier(ModifierKind::Ctrl) => mods.is_ctrl_active(),
                    KeyAction::Modifier(ModifierKind::Alt) => mods.is_alt_active(),
                    KeyAction::Modifier(ModifierKind::Win) => mods.is_win_active(),
                    KeyAction::Modifier(ModifierKind::CapsLock) => caps_on,
                    _ => false,
                };

                let fill = if is_press {
                    palette.key_pressed_bg
                } else if is_mod_active {
                    palette.key_active_bg
                } else if is_hover {
                    palette.key_hover_bg
                } else if cell.def.is_special {
                    palette.key_special_bg
                } else {
                    palette.key_bg
                };

                let rrect = to_rounded(cell.rect, 6.0);
                brush.SetColor(&fill);
                rt.FillRoundedRectangle(&rrect, &brush);

                brush.SetColor(&palette.key_border);
                rt.DrawRoundedRectangle(&rrect, &brush, 1.0, None);

                let main_text = if shift_on {
                    cell.def.shifted
                } else if !caps_on
                    && cell.def.primary.len() == 1
                    && cell.def.primary.as_bytes()[0].is_ascii_uppercase()
                {
                    // 未開 CapsLock 與 Shift 時仍顯示清晰大寫或依狀態切換，這裡採用跟實體鍵帽一致的大寫字母，若開 Caps/Shift 則高亮
                    cell.def.primary
                } else {
                    cell.def.primary
                };

                let sub = cell.def.sub_legend(legend_mode);
                let fg_main = if is_press || is_mod_active {
                    palette.text_active
                } else {
                    palette.text_primary
                };
                let fg_sub = if is_press || is_mod_active {
                    palette.text_active
                } else if cell.def.is_special {
                    palette.sub_text
                } else {
                    palette.text_legend
                };

                if sub.is_empty() || cell.def.primary == "Space" {
                    // 單一置中標籤（或空白鍵附帶底部小字）
                    let center_rc = shrink_d2d(cell.rect, 4.0, 2.0);
                    if cell.def.primary == "Space" && !sub.is_empty() {
                        let label = format!("Space  ({})", sub);
                        draw_str(&rt, &brush, &self.fmt_key_center, &label, center_rc, fg_main);
                    } else {
                        draw_str(
                            &rt,
                            &brush,
                            &self.fmt_key_center,
                            main_text,
                            center_rc,
                            fg_main,
                        );
                    }
                } else {
                    // 左上角顯示英數/符號、右下角顯示 Shanjie 注音或雙拼字根
                    let pad_rc = shrink_d2d(cell.rect, 6.0, 4.0);
                    draw_str(
                        &rt,
                        &brush,
                        &self.fmt_key_top_left,
                        main_text,
                        pad_rc,
                        fg_main,
                    );
                    draw_str(
                        &rt,
                        &brush,
                        &self.fmt_key_bottom_right,
                        sub,
                        pad_rc,
                        fg_sub,
                    );
                }
            }

            let res = rt.EndDraw(None, None);
            if let Err(ref e) = res {
                if e.code() == D2DERR_RECREATE_TARGET {
                    self.target = None;
                    self.brush = None;
                    return Ok(());
                }
            }
            res
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_toolbar_btn(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        text: &str,
        hover: bool,
        pressed: bool,
        is_close: bool,
        palette: &ThemePalette,
    ) {
        let fill = if is_close && (hover || pressed) {
            palette.close_hover
        } else if pressed {
            palette.key_pressed_bg
        } else if hover {
            palette.key_hover_bg
        } else {
            palette.key_special_bg
        };

        let fg = if (is_close && (hover || pressed)) || pressed {
            palette.text_active
        } else {
            palette.header_text
        };

        let rr = to_rounded(rect, 5.0);
        brush.SetColor(&fill);
        rt.FillRoundedRectangle(&rr, brush);
        brush.SetColor(&palette.key_border);
        rt.DrawRoundedRectangle(&rr, brush, 1.0, None);

        draw_str(
            rt,
            brush,
            &self.fmt_btn,
            text,
            shrink_d2d(rect, 2.0, 1.0),
            fg,
        );
    }
}

fn to_rounded(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        },
        radiusX: radius,
        radiusY: radius,
    }
}

fn shrink_d2d(r: RectF, dx: f32, dy: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left + dx,
        top: r.top + dy,
        right: (r.right - dx).max(r.left + dx),
        bottom: (r.bottom - dy).max(r.top + dy),
    }
}

unsafe fn draw_str(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    fmt: &IDWriteTextFormat,
    text: &str,
    rect: D2D_RECT_F,
    color: D2D1_COLOR_F,
) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    brush.SetColor(&color);
    rt.DrawText(&utf16, fmt, &rect, brush, Default::default(), Default::default());
}
