#![windows_subsystem = "windows"]

mod cand_dock;
mod focus_watcher;
mod input;
mod layout;
mod renderer;
mod shanjie;
mod tray;

use cand_dock::{set_dock_slot_height_dip, sync_all_shanjie_popups, CandidateDockHook};
use focus_watcher::{spawn_focus_watcher, WM_AUTOPOPUP_STATE};
use input::{send_shanjie_shift_toggle, ModifierState};
use layout::{build_rows, compute_geometry, ComputedLayout, KeyAction, KeyDef};
use renderer::{D2DRenderer, HoverTarget};
use shanjie::{
    load_osk_font_scale, save_osk_font_scale, show_missing_shanjie_dialog, FontScale,
    HorizontalCandidateGuard, LegendMode, ShanjieEnv,
};
use std::sync::mpsc::Receiver;
use tray::{
    add_tray_icon, load_app_icon, remove_tray_icon, show_tray_menu, CMD_TRAY_EXIT,
    CMD_TRAY_FONT_LARGE, CMD_TRAY_FONT_NORMAL, CMD_TRAY_FONT_SMALL, CMD_TRAY_FONT_XLARGE,
    CMD_TRAY_SHANJIE_SETTINGS, CMD_TRAY_TOGGLE_AUTO, CMD_TRAY_TOGGLE_SHOW, WM_FORCE_QUIT,
    WM_TRAYICON,
};

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const TIMER_REPEAT_INIT: usize = 1;
const TIMER_REPEAT_STEP: usize = 2;
const TIMER_STATE_POLL: usize = 3;

struct AppState {
    env: ShanjieEnv,
    legend_mode: LegendMode,
    font_scale: FontScale,
    rows: Vec<Vec<KeyDef>>,
    computed: ComputedLayout,
    renderer: D2DRenderer,
    mods: ModifierState,
    dpi: f32,
    width_px: u32,
    height_px: u32,
    hover: HoverTarget,
    pressed: HoverTarget,
    tracking_mouse: bool,
    dragging_window: bool,
    drag_start_cursor: POINT,
    drag_start_wnd: (i32, i32),
    /// 是否開啟像 Android 一樣的「有輸入框自動跳出、離開自動收起」模式（預設開啟）
    auto_popup: bool,
    /// 使用者按了右上角「▾ 收起」暫時隱藏同一個輸入框；當切換到其他輸入框或離開再點回來時自動重置
    dismissed_target: Option<isize>,
    current_target: isize,
    #[allow(dead_code)]
    focus_rx: Option<Receiver<(bool, isize)>>,
    #[allow(dead_code)]
    cand_hook: Option<CandidateDockHook>,
    /// 當螢幕鍵盤顯示時自動把善解候選字切換為「橫排」嵌進候選字槽，收起時自動還原使用者原設定
    horiz_guard: HorizontalCandidateGuard,
}

impl AppState {
    fn new(
        env: ShanjieEnv,
        font_scale: FontScale,
        renderer: D2DRenderer,
        width_px: u32,
        height_px: u32,
        dpi: f32,
    ) -> Self {
        let rows = build_rows();
        let scale = dpi / 96.0;
        set_dock_slot_height_dip(font_scale.cand_bar_height());
        let computed = compute_geometry(
            width_px as f32 / scale,
            height_px as f32 / scale,
            &rows,
            font_scale,
        );
        let legend_mode = env.detected_mode;

        Self {
            env,
            legend_mode,
            font_scale,
            rows,
            computed,
            renderer,
            mods: ModifierState::default(),
            dpi,
            width_px,
            height_px,
            hover: HoverTarget::None,
            pressed: HoverTarget::None,
            tracking_mouse: false,
            dragging_window: false,
            drag_start_cursor: POINT::default(),
            drag_start_wnd: (0, 0),
            auto_popup: true,
            dismissed_target: None,
            current_target: 0,
            focus_rx: None,
            cand_hook: None,
            horiz_guard: HorizontalCandidateGuard::new(),
        }
    }

    fn recompute_layout(&mut self) {
        let scale = self.dpi / 96.0;
        let w_dip = (self.width_px as f32 / scale).max(320.0);
        let h_dip = (self.height_px as f32 / scale).max(160.0);
        set_dock_slot_height_dip(self.font_scale.cand_bar_height());
        self.computed = compute_geometry(w_dip, h_dip, &self.rows, self.font_scale);
        self.renderer.resize(self.width_px, self.height_px, self.dpi);
    }

    fn apply_new_font_scale(&mut self, hwnd: HWND, new_scale: FontScale) {
        self.font_scale = new_scale;
        save_osk_font_scale(new_scale);
        self.horiz_guard.update_scale(new_scale);
        self.recompute_layout();
        sync_all_shanjie_popups(hwnd);
    }

    fn hit_test_dip(&self, x_dip: f32, y_dip: f32) -> HoverTarget {
        if self.computed.close_btn.contains(x_dip, y_dip) {
            return HoverTarget::CloseBtn;
        }
        if self.computed.settings_btn.contains(x_dip, y_dip) {
            return HoverTarget::SettingsBtn;
        }
        if self.computed.mode_btn.contains(x_dip, y_dip) {
            return HoverTarget::ModeBtn;
        }
        if self.computed.ime_btn.contains(x_dip, y_dip) {
            return HoverTarget::ImeBtn;
        }
        if self.computed.auto_btn.contains(x_dip, y_dip) {
            return HoverTarget::AutoBtn;
        }
        if self.computed.font_btn.contains(x_dip, y_dip) {
            return HoverTarget::FontBtn;
        }
        for (i, cell) in self.computed.keys.iter().enumerate() {
            if cell.rect.contains(x_dip, y_dip) {
                return HoverTarget::Key(i);
            }
        }
        HoverTarget::None
    }

    fn px_to_dip(&self, px: i32) -> f32 {
        (px as f32) * 96.0 / self.dpi
    }

    fn show_keyboard(&mut self, hwnd: HWND) {
        self.horiz_guard.engage(self.font_scale);
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                self.mods.clear_sticky();
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                let _ = InvalidateRect(hwnd, None, false);
                sync_all_shanjie_popups(hwnd);
            }
        }
    }

    fn hide_keyboard(&mut self, hwnd: HWND) {
        self.horiz_guard.restore();
        self.mods.clear_sticky();
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                self.hover = HoverTarget::None;
                self.pressed = HoverTarget::None;
                self.dragging_window = false;
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    fn trigger_target(&mut self, hwnd: HWND, target: HoverTarget, is_repeat: bool) {
        match target {
            // 右上角「▾」收起按鈕：像 Android 的返回/收起鍵一樣收起小鍵盤至背景待命
            HoverTarget::CloseBtn if !is_repeat => {
                if self.current_target != 0 {
                    self.dismissed_target = Some(self.current_target);
                }
                self.hide_keyboard(hwnd);
            }
            HoverTarget::AutoBtn if !is_repeat => {
                self.auto_popup = !self.auto_popup;
                self.dismissed_target = None;
            }
            HoverTarget::FontBtn if !is_repeat => {
                let next = self.font_scale.next();
                self.apply_new_font_scale(hwnd, next);
            }
            HoverTarget::SettingsBtn if !is_repeat => {
                self.env.open_settings();
            }
            HoverTarget::ModeBtn if !is_repeat => {
                self.legend_mode = self.legend_mode.next();
            }
            HoverTarget::ImeBtn if !is_repeat => {
                send_shanjie_shift_toggle();
            }
            HoverTarget::Key(idx) => {
                if let Some(cell) = self.computed.keys.get(idx) {
                    if is_repeat && !cell.def.repeatable {
                        return;
                    }
                    let action = cell.def.action;
                    match action {
                        KeyAction::VirtualKey(vk) => {
                            self.mods.send_key_with_modifiers(vk);
                        }
                        KeyAction::Modifier(kind) => {
                            self.mods.toggle(kind);
                        }
                        KeyAction::ToggleShanjieImeMode => {
                            send_shanjie_shift_toggle();
                        }
                        KeyAction::CycleLegendMode => {
                            self.legend_mode = self.legend_mode.next();
                        }
                        KeyAction::OpenShanjieSettings => {
                            self.env.open_settings();
                        }
                        KeyAction::CloseApp => {
                            self.hide_keyboard(hwnd);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    // 強制驗證使用者系統已安裝 Shanjie 輸入法
    let env = match ShanjieEnv::detect() {
        Ok(env) => env,
        Err(err_msg) => {
            show_missing_shanjie_dialog(&err_msg);
            unsafe { CoUninitialize() };
            return;
        }
    };

    if let Err(e) = run_window(env) {
        show_missing_shanjie_dialog(&format!("啟動螢幕小鍵盤失敗：{e}"));
    }

    unsafe {
        CoUninitialize();
    }
}

fn run_window(env: ShanjieEnv) -> windows::core::Result<()> {
    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("ShanjieRustOskWnd");

        // 若已有執行中的背景常駐實例，再次點擊執行檔時直接喚出小鍵盤
        if let Ok(existing) = FindWindowW(class_name, None) {
            if !existing.0.is_null() {
                let _ = ShowWindow(existing, SW_SHOWNOACTIVATE);
                return Ok(());
            }
        }

        let app_icon = load_app_icon();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hIcon: app_icon,
            hIconSm: app_icon,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let init_w = 880_i32.min((screen_w - 40).max(560));
        let init_h = 335_i32;
        let init_x = (screen_w - init_w) / 2;
        let init_y = (screen_h - init_h - 68).max(40);

        let ex_style = WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let style = WS_POPUP | WS_THICKFRAME | WS_CLIPCHILDREN;

        let init_scale = load_osk_font_scale();
        let renderer = D2DRenderer::new(init_scale)?;
        let state = Box::new(AppState::new(
            env,
            init_scale,
            renderer,
            init_w as u32,
            init_h as u32,
            96.0,
        ));
        let state_ptr = Box::into_raw(state);

        let hwnd = CreateWindowExW(
            ex_style,
            class_name,
            w!("善解螢幕鍵盤"),
            style,
            init_x,
            init_y,
            init_w,
            init_h,
            None,
            None,
            hinstance,
            Some(state_ptr.cast()),
        )?;

        apply_dwm_chrome(hwnd, (*state_ptr).env.dark_mode);

        let actual_dpi = GetDpiForWindow(hwnd) as f32;
        if (actual_dpi - 96.0).abs() > 0.5 {
            let scale = actual_dpi / 96.0;
            let scaled_w = ((init_w as f32) * scale).round() as i32;
            let scaled_h = ((init_h as f32) * scale).round() as i32;
            let scaled_x = ((screen_w - scaled_w) / 2).max(10);
            let scaled_y = (screen_h - scaled_h - (72.0 * scale) as i32).max(20);
            (*state_ptr).dpi = actual_dpi;
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                scaled_x,
                scaled_y,
                scaled_w,
                scaled_h,
                SWP_NOACTIVATE | SWP_HIDEWINDOW,
            );
        }

        // 註冊右下角系統匣常駐圖示（右鍵可隨時切換自動彈出或完全結束程式）
        add_tray_icon(hwnd);

        // 啟動獨立背景執行緒監聽全系統輸入框焦點（像 Android 一樣偵測到輸入框立即彈出，離開立即隱藏）
        (*state_ptr).focus_rx = Some(spawn_focus_watcher(hwnd));
        // 啟動 Shanjie 候選字窗與中英提示窗即時吸附 Hook，把候選字直接吸到螢幕鍵盤的候選字槽上
        (*state_ptr).cand_hook = Some(CandidateDockHook::install(hwnd));

        let _ = SetTimer(hwnd, TIMER_STATE_POLL, 150, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

unsafe fn apply_dwm_chrome(hwnd: HWND, dark_mode: bool) {
    let corner = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &corner as *const _ as *const _,
        std::mem::size_of_val(&corner) as u32,
    );

    let dark_bool: i32 = if dark_mode { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark_bool as *const _ as *const _,
        std::mem::size_of_val(&dark_bool) as u32,
    );

    let border_color: COLORREF = if dark_mode {
        COLORREF(0x00564944)
    } else {
        COLORREF(0x00E0D5CE)
    };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR,
        &border_color as *const _ as *const _,
        std::mem::size_of_val(&border_color) as u32,
    );
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),

        WM_NCCALCSIZE if wparam.0 != 0 => LRESULT(0),

        WM_FORCE_QUIT | WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }

        // 背景輸入框焦點偵測事件：有輸入框 -> 自動跳出；沒有輸入框 -> 自動收起！
        WM_AUTOPOPUP_STATE => {
            let editable = wparam.0 != 0;
            let target_id = lparam.0;
            state.current_target = target_id;

            if !editable {
                // 離開輸入框時，清除手動收起記憶，並在自動模式下立刻收起鍵盤
                state.dismissed_target = None;
                if state.auto_popup && !state.dragging_window && state.pressed == HoverTarget::None {
                    state.hide_keyboard(hwnd);
                }
            } else if state.auto_popup {
                // 點進了新的輸入框：除非使用者剛剛對「同一個輸入框」手動按過 ▾ 收起，否則立即自動跳出
                if state.dismissed_target != Some(target_id) {
                    state.dismissed_target = None;
                    state.show_keyboard(hwnd);
                }
            }
            LRESULT(0)
        }

        // 右下角系統匣圖示點擊互動
        WM_TRAYICON => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                WM_LBUTTONUP => {
                    if IsWindowVisible(hwnd).as_bool() {
                        state.hide_keyboard(hwnd);
                    } else {
                        state.dismissed_target = None;
                        state.show_keyboard(hwnd);
                    }
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    let visible = IsWindowVisible(hwnd).as_bool();
                    match show_tray_menu(hwnd, visible, state.auto_popup, state.font_scale) {
                        CMD_TRAY_TOGGLE_SHOW => {
                            if visible {
                                state.hide_keyboard(hwnd);
                            } else {
                                state.dismissed_target = None;
                                state.show_keyboard(hwnd);
                            }
                        }
                        CMD_TRAY_TOGGLE_AUTO => {
                            state.auto_popup = !state.auto_popup;
                            state.dismissed_target = None;
                            if !state.auto_popup {
                                state.show_keyboard(hwnd);
                            }
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                        CMD_TRAY_FONT_SMALL => {
                            state.apply_new_font_scale(hwnd, FontScale::Small);
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                        CMD_TRAY_FONT_NORMAL => {
                            state.apply_new_font_scale(hwnd, FontScale::Normal);
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                        CMD_TRAY_FONT_LARGE => {
                            state.apply_new_font_scale(hwnd, FontScale::Large);
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                        CMD_TRAY_FONT_XLARGE => {
                            state.apply_new_font_scale(hwnd, FontScale::ExtraLarge);
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                        CMD_TRAY_SHANJIE_SETTINGS => {
                            state.env.open_settings();
                        }
                        CMD_TRAY_EXIT => {
                            let _ = DestroyWindow(hwnd);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }

        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);

            let border = (6.0 * state.dpi / 96.0).round() as i32;
            let w = state.width_px as i32;
            let h = state.height_px as i32;

            let left = pt.x < border;
            let right = pt.x >= w - border;
            let top = pt.y < border;
            let bottom = pt.y >= h - border;

            let hit = match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, _, _, _) => HTLEFT,
                (_, true, _, _) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => HTCLIENT,
            };
            LRESULT(hit as isize)
        }

        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            let scale = state.dpi / 96.0;
            mmi.ptMinTrackSize.x = (600.0 * scale) as i32;
            mmi.ptMinTrackSize.y = (250.0 * scale) as i32;
            LRESULT(0)
        }

        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as f32;
            state.dpi = new_dpi;
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            state.recompute_layout();
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }

        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if w > 0 && h > 0 {
                state.width_px = w;
                state.height_px = h;
                state.recompute_layout();
                let _ = InvalidateRect(hwnd, None, false);
                sync_all_shanjie_popups(hwnd);
            }
            LRESULT(0)
        }

        WM_ERASEBKGND => LRESULT(1),

        WM_PAINT => {
            let _ = state.renderer.draw(
                hwnd,
                state.width_px,
                state.height_px,
                state.dpi,
                state.env.dark_mode,
                state.auto_popup,
                state.font_scale,
                state.legend_mode,
                &state.computed,
                &state.mods,
                state.hover,
                state.pressed,
            );
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }

        WM_MOUSEMOVE => {
            if !state.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                state.tracking_mouse = true;
            }

            if state.dragging_window {
                let mut cur = POINT::default();
                if GetCursorPos(&mut cur).is_ok() {
                    let nx = state.drag_start_wnd.0 + (cur.x - state.drag_start_cursor.x);
                    let ny = state.drag_start_wnd.1 + (cur.y - state.drag_start_cursor.y);
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        nx,
                        ny,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    sync_all_shanjie_popups(hwnd);
                }
                return LRESULT(0);
            }

            let x_px = (lparam.0 & 0xFFFF) as i16 as i32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let target = state.hit_test_dip(state.px_to_dip(x_px), state.px_to_dip(y_px));
            if target != state.hover {
                state.hover = target;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            state.tracking_mouse = false;
            if state.hover != HoverTarget::None {
                state.hover = HoverTarget::None;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }

        WM_LBUTTONDOWN => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as i32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let x_dip = state.px_to_dip(x_px);
            let y_dip = state.px_to_dip(y_px);

            let target = state.hit_test_dip(x_dip, y_dip);
            SetCapture(hwnd);

            if target == HoverTarget::None && y_dip <= state.computed.header_height {
                let mut cur = POINT::default();
                let mut rc = RECT::default();
                if GetCursorPos(&mut cur).is_ok() && GetWindowRect(hwnd, &mut rc).is_ok() {
                    state.dragging_window = true;
                    state.drag_start_cursor = cur;
                    state.drag_start_wnd = (rc.left, rc.top);
                }
            } else if target != HoverTarget::None {
                state.pressed = target;
                let is_ime_toggle = matches!(target, HoverTarget::ImeBtn)
                    || matches!(
                        target,
                        HoverTarget::Key(idx)
                            if state
                                .computed
                                .keys
                                .get(idx)
                                .is_some_and(|k| k.def.action == KeyAction::ToggleShanjieImeMode)
                    );
                if !is_ime_toggle {
                    state.trigger_target(hwnd, target, false);
                }
                let _ = InvalidateRect(hwnd, None, false);

                if let HoverTarget::Key(idx) = target {
                    if state.computed.keys.get(idx).is_some_and(|k| k.def.repeatable) {
                        let _ = SetTimer(hwnd, TIMER_REPEAT_INIT, 380, None);
                    }
                }
            }
            LRESULT(0)
        }

        WM_LBUTTONUP => {
            let _ = KillTimer(hwnd, TIMER_REPEAT_INIT);
            let _ = KillTimer(hwnd, TIMER_REPEAT_STEP);
            let was_pressed = state.pressed;
            let x_px = (lparam.0 & 0xFFFF) as i16 as i32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let release_target = state.hit_test_dip(state.px_to_dip(x_px), state.px_to_dip(y_px));

            if state.dragging_window || state.pressed != HoverTarget::None {
                state.dragging_window = false;
                state.pressed = HoverTarget::None;
                let _ = InvalidateRect(hwnd, None, false);
            }
            let _ = ReleaseCapture();

            if was_pressed != HoverTarget::None && was_pressed == release_target {
                let is_ime_toggle = matches!(was_pressed, HoverTarget::ImeBtn)
                    || matches!(
                        was_pressed,
                        HoverTarget::Key(idx)
                            if state
                                .computed
                                .keys
                                .get(idx)
                                .is_some_and(|k| k.def.action == KeyAction::ToggleShanjieImeMode)
                    );
                if is_ime_toggle {
                    send_shanjie_shift_toggle();
                }
            }
            LRESULT(0)
        }

        WM_TIMER => {
            match wparam.0 {
                TIMER_REPEAT_INIT => {
                    let _ = KillTimer(hwnd, TIMER_REPEAT_INIT);
                    if let HoverTarget::Key(_) = state.pressed {
                        state.trigger_target(hwnd, state.pressed, true);
                        let _ = SetTimer(hwnd, TIMER_REPEAT_STEP, 45, None);
                    }
                }
                TIMER_REPEAT_STEP => {
                    if let HoverTarget::Key(_) = state.pressed {
                        state.trigger_target(hwnd, state.pressed, true);
                    } else {
                        let _ = KillTimer(hwnd, TIMER_REPEAT_STEP);
                    }
                }
                TIMER_STATE_POLL => {
                    if state.env.refresh_theme_and_settings() {
                        apply_dwm_chrome(hwnd, state.env.dark_mode);
                    }
                    if IsWindowVisible(hwnd).as_bool() {
                        sync_all_shanjie_popups(hwnd);
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }

        WM_SETTINGCHANGE => {
            if state.env.refresh_theme_and_settings() {
                apply_dwm_chrome(hwnd, state.env.dark_mode);
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }

        WM_DESTROY => {
            state.horiz_guard.restore();
            state.cand_hook = None;
            remove_tray_icon(hwnd);
            let _ = KillTimer(hwnd, TIMER_REPEAT_INIT);
            let _ = KillTimer(hwnd, TIMER_REPEAT_STEP);
            let _ = KillTimer(hwnd, TIMER_STATE_POLL);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            PostQuitMessage(0);
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
