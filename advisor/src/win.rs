//! Native Windows companion. Only a refresh ticket goes back to the local server.
use crate::{model::*, view::*};
use std::{
    cell::RefCell,
    collections::HashMap,
    env, mem,
    path::PathBuf,
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

struct Window {
    ui: Ui,
    feed: Feed,
    examples: Vec<Snapshot>,
    names: Names,
    scene: Rc<Scene>,
    scale: f32,
    hover: Option<Act>,
}
thread_local! {static APP:RefCell<Option<Window>>=const{RefCell::new(None)};}
fn access<T>(run: impl FnOnce(&mut Window) -> T) -> T {
    APP.with(|app| run(app.borrow_mut().as_mut().unwrap()))
}

// Reject left-over snapshots after a stop or PID reuse. The process handle is
// only queried for liveness and creation time. No game-client access is needed.
fn server_alive(pid: u32, stamp: u64) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut t = [FILETIME::default(); 4];
        let mut status = 0;
        let running =
            GetExitCodeProcess(process, &mut status) != 0 && status == STILL_ACTIVE as u32;
        let known = GetProcessTimes(process, &mut t[0], &mut t[1], &mut t[2], &mut t[3]) != 0;
        CloseHandle(process);
        let birth =
            ((u64::from(t[0].dwHighDateTime) << 32) | u64::from(t[0].dwLowDateTime)) / 10000;
        running && (!known || birth.saturating_sub(11644473600000) <= stamp.saturating_add(1500))
    }
}
impl Window {
    fn refresh(&mut self) {
        let board = if self.ui.demo {
            &self.examples[self.ui.sample]
        } else {
            &self.feed.snapshot
        };
        self.scene =
            Rc::new(
                self.ui
                    .render(board, &self.names, self.feed.status, self.feed.preview),
            );
        self.hover = None;
    }
    fn act(&mut self, a: Act) {
        if a == Act::Refresh {
            // F5 and clicks share the same visible action and coalescing rules.
            if self
                .scene
                .actions
                .iter()
                .any(|(_, action)| *action == Act::Refresh)
            {
                let sent = self.feed.request_refresh().is_ok();
                self.ui.start_refresh(&self.feed.snapshot, sent);
                self.refresh();
            }
            return;
        }
        let board = if self.ui.demo {
            &self.examples[self.ui.sample]
        } else {
            &self.feed.snapshot
        };
        self.ui.apply(a, board);
        self.refresh();
    }
    fn poll(&mut self) -> bool {
        let pending = self.feed.snapshot.pending_key();
        if self.feed.poll(server_alive) {
            self.ui.update(&mut self.feed.snapshot, pending);
        } else if !self.ui.tick() {
            return false;
        }
        self.refresh();
        true
    }
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn at(&self, lp: LPARAM) -> Option<Act> {
        let x = (lp as i16) as f32 / self.scale;
        let y = ((lp >> 16) as i16) as f32 / self.scale;
        self.scene.at(x.floor() as i32, y.floor() as i32)
    }
}

// GDI and font selection can dispatch nested window messages. Paint from
// an immutable display list with no outstanding borrow of the application.
struct PaintFrame {
    scale: f32,
    scene: Rc<Scene>,
    hover: Option<Act>,
}

impl PaintFrame {
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn rect(&self, r: Rect) -> RECT {
        RECT {
            left: self.px(r.0),
            top: self.px(r.1),
            right: self.px(r.0 + r.2),
            bottom: self.px(r.1 + r.3),
        }
    }
    unsafe fn paint(&self, dc: HDC) {
        let width = self.px(W);
        let height = self.px(self.scene.height);
        let buf = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, width, height);
        let old = SelectObject(buf, bitmap);
        SetBkMode(buf, TRANSPARENT as i32);
        let mut fonts = HashMap::new();
        let previous = GetCurrentObject(buf, OBJ_FONT as u32);
        for mark in &self.scene.marks {
            match mark {
                Mark::Fill(r, c) => {
                    let brush = CreateSolidBrush(bgr(*c));
                    FillRect(buf, &self.rect(*r), brush);
                    DeleteObject(brush);
                }
                Mark::Text(r, text, size, color, bold, align) => {
                    // A zero-length Vec has no readable string pointer. Some
                    // DrawTextW implementations probe it even with count zero.
                    if text.is_empty() {
                        continue;
                    }
                    let font = *fonts.entry((*size, *bold)).or_insert_with(|| {
                        CreateFontW(
                            -self.px(*size),
                            0,
                            0,
                            0,
                            if *bold { 650 } else { 400 },
                            0,
                            0,
                            0,
                            DEFAULT_CHARSET as u32,
                            0,
                            0,
                            CLEARTYPE_QUALITY as u32,
                            0,
                            w!("Microsoft YaHei UI"),
                        )
                    });
                    SelectObject(buf, font);
                    SetTextColor(buf, bgr(*color));
                    let w: Vec<u16> = text.encode_utf16().collect();
                    let flag = match align {
                        Align::Left => DT_LEFT,
                        Align::Right => DT_RIGHT,
                        Align::Center => DT_CENTER,
                    };
                    DrawTextW(
                        buf,
                        w.as_ptr(),
                        w.len() as i32,
                        &mut self.rect(*r),
                        flag | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                    );
                }
            }
        }
        if let Some(hover) = self.hover {
            if let Some((r, _)) = self.scene.actions.iter().find(|(_, a)| *a == hover) {
                let brush = CreateSolidBrush(bgr(if r.1 < 44 { 0xf1d28e } else { 0x88aa99 }));
                FrameRect(buf, &self.rect(*r), brush);
                DeleteObject(brush);
            }
        }
        SelectObject(buf, previous);
        for font in fonts.values() {
            DeleteObject(*font);
        }
        BitBlt(dc, 0, 0, width, height, buf, 0, 0, SRCCOPY);
        SelectObject(buf, old);
        DeleteObject(bitmap);
        DeleteDC(buf);
    }
}
fn bgr(rgb: u32) -> u32 {
    (rgb & 0xff00) | ((rgb & 255) << 16) | (rgb >> 16)
}

// Release the state borrow before Win32 functions that can dispatch more messages.
unsafe fn resize(hwnd: HWND) {
    if IsIconic(hwnd) != 0 {
        return;
    }
    let mut work = MONITORINFO {
        cbSize: mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut work);
    let r = work.rcWork;
    let mut old = RECT::default();
    GetWindowRect(hwnd, &mut old);
    let (width, height, pin) = access(|a| (a.px(W), a.px(a.scene.height), a.ui.pin));
    let x = old.left.min(r.right - width).max(r.left);
    let y = old.top.min(r.bottom - height).max(r.top);
    SetWindowPos(
        hwnd,
        if pin { HWND_TOPMOST } else { HWND_NOTOPMOST },
        x,
        y,
        width,
        height,
        SWP_NOACTIVATE,
    );
    InvalidateRect(hwnd, null(), 0);
}
unsafe fn perform(hwnd: HWND, action: Act) {
    match action {
        Act::Close => {
            DestroyWindow(hwnd);
        }
        Act::Minimize => {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
        _ => {
            access(|app| app.act(action));
            resize(hwnd)
        }
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut info = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut info);
            let frame = access(|a| PaintFrame {
                scale: a.scale,
                scene: Rc::clone(&a.scene),
                hover: a.hover,
            });
            frame.paint(dc);
            EndPaint(hwnd, &info);
            return 0;
        }
        WM_TIMER => {
            if access(|a| a.poll()) {
                resize(hwnd)
            }
            return 0;
        }
        WM_LBUTTONDOWN => {
            if let Some(act) = access(|a| a.at(lp)) {
                perform(hwnd, act)
            } else if access(|a| ((lp >> 16) as i16 as i32) < a.px(44)) {
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            let (hover, changed) = access(|a| {
                let next = a.at(lp);
                let changed = next != a.hover;
                a.hover = next;
                (next, changed)
            });
            SetCursor(LoadCursorW(
                null_mut(),
                if hover.is_some() { IDC_HAND } else { IDC_ARROW },
            ));
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            let mut e = TRACKMOUSEEVENT {
                cbSize: mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut e);
            return 0;
        }
        0x02a3 => {
            access(|a| a.hover = None);
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        WM_MOUSEWHEEL => {
            perform(hwnd, Act::Page(if (wp >> 16) as i16 > 0 { -1 } else { 1 }));
            return 0;
        }
        WM_KEYDOWN => {
            let a = match wp as u16 {
                VK_F5 if lp & (1 << 30) == 0 => Act::Refresh,
                VK_LEFT => Act::Prev,
                VK_RIGHT | VK_SPACE => Act::Next,
                VK_ESCAPE => Act::Back,
                VK_PRIOR => Act::Page(-1),
                VK_NEXT => Act::Page(1),
                VK_1..=VK_3 => Act::Plan(wp - VK_1 as usize),
                _ => return DefWindowProcW(hwnd, msg, wp, lp),
            };
            perform(hwnd, a);
            return 0;
        }
        WM_SIZE if wp == SIZE_RESTORED as usize => {
            // On restore, a new snapshot may have arrived while minimized.
            let correct = access(|a| a.px(a.scene.height) == ((lp >> 16) & 65535) as i32);
            if !correct {
                PostMessageW(hwnd, WM_APP, 0, 0);
            }
        }
        WM_APP => {
            resize(hwnd);
            return 0;
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub fn run() {
    let mut args = env::args_os().skip(1);
    let mut demo_mode = false;
    let mut file = None;
    while let Some(a) = args.next() {
        if a == "--demo" {
            demo_mode = true
        } else if a == "--file" {
            file = args.next().map(PathBuf::from)
        }
    }
    let preview = file.is_some();
    let path = file
        .or_else(|| env::var_os("ENIGMA_ADVISOR_PATH").map(PathBuf::from))
        .or_else(|| {
            env::current_exe()
                .ok()
                .map(|p| p.with_file_name("battle-advisor.json"))
        })
        .unwrap_or_else(|| PathBuf::from("battle-advisor.json"));
    unsafe {
        SetProcessDPIAware();
        let inst = GetModuleHandleW(null());
        let class = w!("Enigma.R1999.Advisor");
        let wc = WNDCLASSW {
            hInstance: inst,
            lpfnWndProc: Some(proc),
            lpszClassName: class,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            ..Default::default()
        };
        let dc = GetDC(null_mut());
        let dpi = GetDeviceCaps(dc, LOGPIXELSY as i32);
        ReleaseDC(null_mut(), dc);
        let mut screen = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut screen as *mut RECT).cast(), 0);
        let scale = (dpi as f32 / 96.)
            .min((screen.bottom - screen.top - 8) as f32 / 604.)
            .min((screen.right - screen.left) as f32 / W as f32)
            .max(0.75);
        let mut app = Window {
            ui: Ui::default(),
            examples: examples(),
            names: names(),
            feed: Feed::new(path, preview),
            scene: Rc::new(Scene::default()),
            scale,
            hover: None,
        };
        app.poll();
        app.ui.pin = true;
        app.ui.demo = demo_mode;
        app.refresh();
        let (w, h) = (app.px(W), app.px(app.scene.height));
        APP.with(|slot| *slot.borrow_mut() = Some(app));
        let hwnd = if RegisterClassW(&wc) == 0 {
            null_mut()
        } else {
            CreateWindowExW(
                WS_EX_APPWINDOW | WS_EX_TOPMOST,
                class,
                w!("1999 战术手札"),
                WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
                screen.right - w - 24,
                screen.top + 36,
                w,
                h,
                null_mut(),
                null_mut(),
                inst,
                null(),
            )
        };
        if hwnd.is_null() || SetTimer(hwnd, 1, 100, None) == 0 {
            MessageBoxW(
                null_mut(),
                w!("无法创建战术手札窗口。"),
                w!("1999"),
                MB_ICONERROR,
            );
            return;
        }
        resize(hwnd);
        ShowWindow(hwnd, SW_SHOWNORMAL);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
