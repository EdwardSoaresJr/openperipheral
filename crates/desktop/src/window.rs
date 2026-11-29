// SPDX-License-Identifier: GPL-3.0-only
use crate::client::{self, Managed, Snapshot};
use crate::simulation::{COLORS, EFFECTS, PUMPS, Profile};
use std::{
    cell::RefCell,
    ffi::c_void,
    io,
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Registry::*},
    UI::{
        Controls::{
            DRAWITEMSTRUCT, Dialogs::*, EM_SETMARGINS, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED,
        },
        Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::*,
    },
};

const NAV: [&str; 7] = [
    "Overview",
    "Devices",
    "Cooling",
    "Lighting",
    "Profiles",
    "Diagnostics",
    "Settings",
];
const REFRESH: usize = 200;
const EXPORT: usize = 201;
const SIMULATION: usize = 202;
const THEME: usize = 203;
const PROFILE_CONTROL: usize = 210;
const BACK: u32 = 0x00f5f3f0;
const INK: u32 = 0x00342e24;
const DARK_BACK: u32 = 0x00221e1a;
const DARK_INK: u32 = 0x00f2eee9;
const STATIC: u32 = WS_CHILD | WS_VISIBLE;
const BUTTON: u32 = STATIC | WS_TABSTOP | BS_OWNERDRAW as u32;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[derive(Clone, Copy)]
enum Theme {
    System,
    Dark,
    Light,
}

impl Theme {
    fn preferences_path() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|dir| {
            PathBuf::from(dir)
                .join("OpenPeripheral")
                .join("appearance-v1.txt")
        })
    }
    fn load(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path).as_deref() {
            Ok("Dark") => Self::Dark,
            Ok("Light") => Self::Light,
            _ => Self::System,
        }
    }
    fn save(self, path: &std::path::Path) -> io::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("missing settings directory"))?;
        std::fs::create_dir_all(parent)?;
        let temporary = parent.join(format!("appearance-{}.tmp", std::process::id()));
        std::fs::write(&temporary, self.label())?;
        let result = std::fs::rename(&temporary, path);
        if result.is_err() {
            let _ = std::fs::remove_file(temporary);
        }
        result
    }
    fn dark(self) -> bool {
        match self {
            Self::Dark => true,
            Self::Light => false,
            Self::System => {
                let mut value: u32 = 1;
                let mut size: u32 = 4;
                // SAFETY: Both registry names and the DWORD buffer are valid.
                let result = unsafe {
                    RegGetValueW(
                        HKEY_CURRENT_USER,
                        wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
                            .as_ptr(),
                        wide("AppsUseLightTheme").as_ptr(),
                        RRF_RT_REG_DWORD,
                        null_mut(),
                        (&mut value as *mut u32).cast(),
                        &mut size,
                    )
                };
                result == 0 && value == 0
            }
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }
    fn next(self) -> Self {
        match self {
            Self::System => Self::Dark,
            Self::Dark => Self::Light,
            Self::Light => Self::System,
        }
    }
}

enum Update {
    Snapshot(Box<Snapshot>),
    Fault(client::Error),
}

fn worker(wanted: Receiver<bool>, update: Sender<Update>) {
    let service_path = client::service_path();
    let mut managed: Option<Managed> = None;
    loop {
        match wanted.recv_timeout(Duration::from_millis(300)) {
            Ok(simulation) => {
                if managed
                    .as_ref()
                    .is_some_and(|child| child.simulation != simulation)
                {
                    managed.take();
                }
                let response = (|| {
                    if managed.is_none() {
                        let path = service_path.as_ref().map_err(|_| client::Error::Startup)?;
                        managed = Some(Managed::start(path, simulation)?);
                    }
                    managed.as_mut().expect("managed service").snapshot()
                })();
                let event = match response {
                    Ok(reply) => Update::Snapshot(Box::new(reply)),
                    Err(error) => {
                        managed.take();
                        Update::Fault(error)
                    }
                };
                if update.send(event).is_err() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if managed.as_mut().is_some_and(Managed::exited) {
                    managed.take();
                    if update
                        .send(Update::Fault(client::Error::Disconnected))
                        .is_err()
                    {
                        break;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

struct Palette {
    brush: HBRUSH,
    panel: HBRUSH,
    ink: u32,
    accent: u32,
    button: HBRUSH,
    selected: HBRUSH,
    divider: HBRUSH,
}

impl Palette {
    fn new(dark: bool) -> Self {
        let (back, panel, ink, accent) = if dark {
            (DARK_BACK, 0x002a2520, DARK_INK, 0x00c9c984)
        } else {
            (BACK, 0x00ffffff, INK, 0x00634b09)
        };
        // SAFETY: These are valid COLORREF values.
        unsafe {
            Self {
                brush: CreateSolidBrush(back),
                panel: CreateSolidBrush(panel),
                ink,
                accent,
                button: CreateSolidBrush(if dark { 0x00362d26 } else { 0x00fafafa }),
                selected: CreateSolidBrush(if dark { 0x00504a28 } else { 0x00e8ead8 }),
                divider: CreateSolidBrush(if dark { 0x00514940 } else { 0x00d9d5ce }),
            }
        }
    }
}
impl Drop for Palette {
    fn drop(&mut self) {
        // SAFETY: Brushes are owned by this palette.
        unsafe {
            DeleteObject(self.brush);
            DeleteObject(self.panel);
            DeleteObject(self.button);
            DeleteObject(self.selected);
            DeleteObject(self.divider);
        }
    }
}

struct App {
    window: HWND,
    logo: HWND,
    caption: HWND,
    header: HWND,
    connection: HWND,
    guidance: HWND,
    body: HWND,
    aside: HWND,
    notice: HWND,
    refresh: HWND,
    export: HWND,
    simulate_button: HWND,
    theme_button: HWND,
    profile_buttons: [HWND; 8],
    profile: Profile,
    nav: [HWND; 7],
    font: HFONT,
    large: HFONT,
    brand: HFONT,
    mono: HFONT,
    palette: Palette,
    theme: Theme,
    page: usize,
    simulation: bool,
    busy: bool,
    status: Option<Box<Snapshot>>,
    events: Vec<String>,
    connection_text: String,
    notice_text: String,
    request: Option<Sender<bool>>,
    updates: Receiver<Update>,
    worker: Option<std::thread::JoinHandle<()>>,
    smoke: bool,
    started: Instant,
}

impl App {
    fn new(simulation: bool, theme: Theme, smoke: bool) -> Self {
        let (request, wanted) = mpsc::channel();
        let (update, updates) = mpsc::channel();
        Self {
            window: null_mut(),
            logo: null_mut(),
            caption: null_mut(),
            header: null_mut(),
            connection: null_mut(),
            guidance: null_mut(),
            body: null_mut(),
            aside: null_mut(),
            notice: null_mut(),
            refresh: null_mut(),
            export: null_mut(),
            simulate_button: null_mut(),
            theme_button: null_mut(),
            profile_buttons: [null_mut(); 8],
            profile: if smoke {
                Profile::default()
            } else {
                Profile::path()
                    .and_then(|path| Profile::load(&path).ok())
                    .unwrap_or_default()
            },
            nav: [null_mut(); 7],
            font: make_font(16, "Segoe UI", 400),
            large: make_font(26, "Segoe UI", 600),
            brand: make_font(21, "Segoe UI", 600),
            mono: make_font(16, "Consolas", 400),
            palette: Palette::new(theme.dark()),
            theme,
            page: if simulation { 1 } else { 0 },
            simulation,
            busy: false,
            status: None,
            events: Vec::new(),
            connection_text: "Connecting to companion service…".into(),
            notice_text: String::new(),
            request: Some(request),
            updates,
            worker: Some(std::thread::spawn(move || worker(wanted, update))),
            smoke,
            started: Instant::now(),
        }
    }

    fn initialize(&mut self, hwnd: HWND) {
        self.window = hwnd;
        self.logo = self.control("STATIC", "OpenPeripheral", STATIC, 1, self.brand);
        self.caption = self.control("STATIC", "Navigation", STATIC, 2, self.font);
        self.header = self.control("STATIC", "", STATIC, 3, self.large);
        self.connection = self.control("STATIC", "", STATIC, 4, self.font);
        self.guidance = self.control("STATIC", "", STATIC, 5, self.font);
        for (i, name) in NAV.iter().enumerate() {
            self.nav[i] = self.control("BUTTON", name, BUTTON, 100 + i, self.font);
        }
        self.body = self.control(
            "EDIT",
            "",
            STATIC
                | WS_TABSTOP
                | WS_VSCROLL
                | WS_BORDER
                | ES_MULTILINE as u32
                | ES_READONLY as u32
                | ES_AUTOVSCROLL as u32,
            6,
            self.mono,
        );
        self.aside = self.control(
            "EDIT",
            "",
            STATIC | WS_BORDER | ES_MULTILINE as u32 | ES_READONLY as u32,
            8,
            self.font,
        );
        self.refresh = self.control("BUTTON", "&Refresh", BUTTON, REFRESH, self.font);
        self.export = self.control("BUTTON", "&Export JSON…", BUTTON, EXPORT, self.font);
        self.simulate_button = self.control("BUTTON", "", BUTTON, SIMULATION, self.font);
        self.theme_button = self.control("BUTTON", "", BUTTON, THEME, self.font);
        for index in 0..self.profile_buttons.len() {
            self.profile_buttons[index] =
                self.control("BUTTON", "", BUTTON, PROFILE_CONTROL + index, self.font);
        }
        self.notice = self.control("STATIC", "", STATIC, 7, self.font);
        // SAFETY: hwnd is the live main window; the timer only dispatches a local message.
        unsafe {
            SetTimer(hwnd, 1, 50, None);
            SendMessageW(self.body, EM_SETMARGINS, 3, 12 | (12 << 16));
            SendMessageW(self.aside, EM_SETMARGINS, 3, 12 | (12 << 16));
        }
        self.layout();
        self.refresh();
    }

    fn control(&self, class: &str, title: &str, style: u32, id: usize, font: HFONT) -> HWND {
        // SAFETY: Window titles are NUL-terminated; parent and font live for the message loop.
        unsafe {
            let ctrl = CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(title).as_ptr(),
                style,
                0,
                0,
                0,
                0,
                self.window,
                id as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            SendMessageW(ctrl, WM_SETFONT, font as WPARAM, 1);
            ctrl
        }
    }

    fn layout(&self) {
        // SAFETY: RECT is writable and the window lives throughout the callback.
        let mut rect = RECT::default();
        unsafe {
            GetClientRect(self.window, &mut rect);
        }
        let (w, h) = (rect.right.max(640), rect.bottom.max(450));
        let compact = w < 850;
        let left = if compact { 172 } else { 234 };
        let nav_width = if compact { 137 } else { 180 };
        let span = w - left - 22;
        let side = if w >= 1080 { 236 } else { 0 };
        let profile_page = self.simulation && (2..=4).contains(&self.page);
        let body_height = if profile_page {
            (h - 297).min(405)
        } else if self.page == 1 && !self.simulation {
            h - 225
        } else {
            (h - 225).min(445)
        };
        let place = |ctrl, x, y, width, height| {
            // SAFETY: Child controls belong to this window and can be repositioned.
            unsafe {
                MoveWindow(ctrl, x, y, width, height, 1);
            }
        };
        place(self.logo, 18, 20, left - 25, 34);
        place(self.caption, 20, 76, nav_width, 23);
        for (i, ctrl) in self.nav.iter().enumerate() {
            place(*ctrl, 18, 105 + i as i32 * 36, nav_width, 31);
        }
        place(self.header, left, 17, span, 38);
        place(self.connection, left, 63, span, 28);
        place(self.guidance, left, 96, span, 26);
        place(self.body, left, 134, span - side, body_height);
        if side > 0 {
            place(self.aside, left + span - side + 14, 134, side - 14, 226);
        }
        // SAFETY: The supplementary panel is hidden at narrower widths.
        unsafe {
            ShowWindow(self.aside, if side > 0 { SW_SHOWNA } else { SW_HIDE });
        }
        let actions = 148 + body_height;
        place(self.refresh, left, actions, 100, 31);
        place(self.export, left + 110, actions, 129, 31);
        place(self.simulate_button, left + 249, actions, 163, 31);
        place(self.theme_button, 18, h - 76, nav_width, 32);
        let labels = self.profile_labels();
        let width = span / 4;
        for (index, (&button, label)) in self.profile_buttons.iter().zip(&labels).enumerate() {
            place(
                button,
                left + (index % 4) as i32 * width,
                actions + 36 + (index / 4) as i32 * 34,
                width - 5,
                30,
            );
            set(button, label);
            // SAFETY: Buttons are owned by the main window.
            unsafe {
                ShowWindow(button, if label.is_empty() { SW_HIDE } else { SW_SHOWNA });
            }
        }
        place(
            self.notice,
            left,
            actions + if profile_page { 107 } else { 40 },
            span,
            26,
        );
    }

    fn refresh(&mut self) {
        if self.busy {
            return;
        }
        if self
            .request
            .as_ref()
            .is_some_and(|r| r.send(self.simulation).is_ok())
        {
            self.busy = true;
            self.connection_text = "Refreshing companion service…".into();
        } else {
            self.connection_text = "Companion service worker unavailable".into();
        }
        self.render();
    }

    fn handle_update(&mut self) {
        while let Ok(update) = self.updates.try_recv() {
            self.busy = false;
            match update {
                Update::Snapshot(status) => {
                    self.connection_text = if !status.inventory_available {
                        "Service connected · IPC v1 · inventory unavailable"
                    } else if self.simulation {
                        "Service connected · IPC v1 · SIMULATION"
                    } else {
                        "Service connected · IPC v1 · PASSIVE INVENTORY"
                    }
                    .into();
                    self.status = Some(status);
                }
                Update::Fault(error) => {
                    self.connection_text = format!("{error}. Select Refresh to reconnect.");
                    self.events.push(error.to_string());
                    if self.events.len() > 20 {
                        self.events.remove(0);
                    }
                    self.status = None;
                }
            }
            self.render();
        }
        if self.simulation && self.page == 3 && self.profile.effect != 0 {
            // SAFETY: The preview button belongs to the live window.
            unsafe {
                InvalidateRect(self.profile_buttons[1], null(), 0);
            }
        }
        if self.smoke
            && (self.status.as_ref().is_some_and(|s| s.inventory_available)
                && self.started.elapsed() >= Duration::from_millis(500)
                || self.started.elapsed() >= Duration::from_secs(6))
        {
            let mut ready = self.status.as_ref().is_some_and(|s| s.inventory_available);
            if ready && self.simulation {
                self.command(101);
                ready &= self.body_text().contains("Channel 13");
                self.command(102);
                let cooling = self.body_text();
                ready &= cooling.contains("2270 RPM") && cooling.contains("29.1 °C");
                self.command(103);
                self.command(PROFILE_CONTROL + 1);
                ready &= self.body_text().contains("20 LEDs · Solid Lime preview");
            }
            // SAFETY: The smoke test owns this foreground window and its queue.
            unsafe {
                PostQuitMessage(i32::from(!ready));
            }
        }
    }

    fn render(&self) {
        self.layout();
        set(self.header, NAV[self.page]);
        set(self.connection, &self.connection_text);
        set(
            self.guidance,
            if self.simulation {
                "SIMULATED DATA  •  Values and components below come from the demo provider."
            } else {
                "PASSIVE WINDOWS DATA  •  No device settings, firmware queries or cooling commands."
            },
        );
        set(self.notice, &self.notice_text);
        set(
            self.theme_button,
            &format!("Appearance: {}", self.theme.label()),
        );
        set(
            self.simulate_button,
            if self.simulation {
                "Return to &passive"
            } else {
                "Enter &simulation"
            },
        );
        set(self.body, &self.body_text());
        let aside = match self.status.as_ref() {
            Some(s) => format!(
                "\r\nSESSION\r\n\r\nCompanion protocol  v1\r\nInventory rows  {}\r\nHardware session  {}\r\nEvents in snapshot  {}\r\n\r\nControl access  Disabled",
                s.inventory_count,
                s.hardware_session,
                s.events.len()
            ),
            None => "\r\nSESSION\r\n\r\nAwaiting a service snapshot.".into(),
        };
        set(self.aside, &aside);
        // SAFETY: These handles are owned by the running main window.
        unsafe {
            EnableWindow(self.refresh, i32::from(!self.busy));
            EnableWindow(self.simulate_button, i32::from(!self.busy));
            EnableWindow(
                self.export,
                i32::from(
                    !self.busy && self.status.as_ref().is_some_and(|s| s.inventory_available),
                ),
            );
            InvalidateRect(self.window, null(), 1);
            for button in self
                .nav
                .into_iter()
                .chain([
                    self.refresh,
                    self.export,
                    self.simulate_button,
                    self.theme_button,
                ])
                .chain(self.profile_buttons)
            {
                InvalidateRect(button, null(), 1);
            }
        }
    }

    fn draw_button(&self, item: &DRAWITEMSTRUCT) {
        let current = item.CtlID as usize == 100 + self.page;
        let selected = current || item.itemState & ODS_SELECTED != 0;
        let mut label = [0u16; 96];
        let mut text_rect = item.rcItem;
        // SAFETY: The DRAWITEMSTRUCT and its DC are valid for the synchronous notification.
        unsafe {
            FillRect(
                item.hDC,
                &item.rcItem,
                if selected {
                    self.palette.selected
                } else {
                    self.palette.button
                },
            );
            FrameRect(item.hDC, &item.rcItem, self.palette.divider);
            if current {
                let marker = RECT {
                    right: item.rcItem.left + 3,
                    ..item.rcItem
                };
                FillRect(item.hDC, &marker, self.palette.divider);
            }
            let old = SelectObject(item.hDC, self.font);
            SetBkMode(item.hDC, TRANSPARENT as i32);
            SetTextColor(
                item.hDC,
                if selected || item.itemState & ODS_DISABLED != 0 {
                    self.palette.accent
                } else {
                    self.palette.ink
                },
            );
            let len = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
            text_rect.left += 11;
            DrawTextW(
                item.hDC,
                label.as_ptr(),
                len,
                &mut text_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_HIDEPREFIX,
            );
            if self.page == 3 && item.CtlID as usize == PROFILE_CONTROL + 1 {
                let swatch = RECT {
                    left: item.rcItem.right - 28,
                    right: item.rcItem.right - 10,
                    top: item.rcItem.top + 7,
                    bottom: item.rcItem.bottom - 7,
                };
                let brush = CreateSolidBrush(self.profile.swatch(self.started.elapsed()));
                if !brush.is_null() {
                    FillRect(item.hDC, &swatch, brush);
                    DeleteObject(brush);
                }
            }
            SelectObject(item.hDC, old);
            if item.itemState & ODS_FOCUS != 0 {
                let focus = RECT {
                    left: item.rcItem.left + 4,
                    top: item.rcItem.top + 3,
                    right: item.rcItem.right - 3,
                    bottom: item.rcItem.bottom - 3,
                };
                DrawFocusRect(item.hDC, &focus);
            }
        }
    }

    fn body_text(&self) -> String {
        let output = match self.page {
            0 | 1 => {
                let Some(status) = self.status.as_ref() else {
                    return "Waiting for an inventory snapshot.\r\nUse Refresh if the service is disconnected.".into();
                };
                let mut lines = vec![
                    format!(
                        "DEVICE INVENTORY  ·  {} USB/HID rows",
                        status.inventory_count
                    ),
                    String::new(),
                ];
                if !status.inventory_available {
                    lines.push("Windows inventory is currently unavailable.".into());
                }
                for cap in &status.capabilities {
                    lines.push(format!(
                        "  {:<29}  {}",
                        cap.family,
                        if cap.candidate_hid_present {
                            "Candidate interface present"
                        } else {
                            "Candidate interface absent"
                        }
                    ));
                    lines.push(format!(
                        "  Qualification: {}. Evidence: {}.",
                        cap.qualification.replace('_', " "),
                        cap.evidence.replace('_', " ")
                    ));
                    lines.push(String::new());
                }
                if status.link_devices.is_empty() {
                    for component in &status.simulated_components {
                        lines.push(format!("  {}  [SIMULATED]", component.model));
                        lines.push(format!("  {}", component.details));
                        lines.push(String::new());
                    }
                } else {
                    lines.push("LINK DOWNSTREAM DEVICES  [SIMULATED]".into());
                    for device in &status.link_devices {
                        lines.push(format!(
                            "  Port {} · Channel {}   {}",
                            device.port, device.channel, device.name
                        ));
                        lines.push(format!(
                            "  Type {} · Model {}",
                            device.device_type, device.model_id
                        ));
                    }
                    lines.push(String::new());
                }
                if let Some(link) = &status.physical_link {
                    lines.extend(physical_link_lines(link, false));
                    lines.push(String::new());
                }
                if self.page == 1
                    && let Some(inventory) = &status.inventory
                {
                    lines.push(format!(
                        "  {:<5} {:<9} {:<7} {:<7} {:<9} {}",
                        "KIND", "VID:PID", "IFACE", "COLL", "USAGE", "PNP REV"
                    ));
                    for row in &inventory.devices {
                        lines.push(format!(
                            "  {:<5} {}:{} {:<7} {:<7} {}:{} {}",
                            row.kind,
                            row.vendor_id.as_deref().unwrap_or("----"),
                            row.product_id.as_deref().unwrap_or("----"),
                            row.interface_number.map_or("-".into(), |v| v.to_string()),
                            row.collection_number.map_or("-".into(), |v| v.to_string()),
                            row.usage_page.as_deref().unwrap_or("----"),
                            row.usage_id.as_deref().unwrap_or("----"),
                            row.pnp_revision.as_deref().unwrap_or("----")
                        ));
                    }
                } else if self.page == 0 {
                    lines.push(
                        "Open Devices to inspect VID/PID, HID usage, and PnP revision.".into(),
                    );
                    lines.push("Open Diagnostics for service and session events.".into());
                }
                lines.join("\n")
            }
            2 => self.link_page(false),
            3 => self.link_page(true),
            4 if self.simulation => self.profile_summary(),
            4 => "Enter simulation to save and restore a local LINK profile.".into(),
            5 => {
                let mut lines = vec!["SERVICE EVENTS".to_string(), self.connection_text.clone()];
                if let Some(status) = &self.status {
                    lines.push(format!("Hardware session: {}", status.hardware_session));
                    lines.push(format!(
                        "Output transmission: {}",
                        status.transmission.replace('_', " ")
                    ));
                    lines.push("Detected and candidate describe passive evidence only.".into());
                    lines.push("Experimentally observed and verified capabilities require separate physical evidence.".into());
                    if status.hardware_session == "quarantined" {
                        lines.push("Do not retry. Wait for terminal completion and review the bench recovery procedure.".into());
                    }
                    lines.extend(
                        status
                            .events
                            .iter()
                            .map(|event| format!("{} · {}", event.code, event.mode)),
                    );
                    if status.events.is_empty() {
                        lines.push("No diagnostic event in the current snapshot.".into());
                    }
                }
                if !self.events.is_empty() {
                    lines.push("\nThis session".into());
                    lines.extend(self.events.iter().cloned());
                }
                lines.join("\n")
            }
            _ => format!(
                "APPEARANCE\n\nCurrent: {}. Select Appearance to cycle System, Dark, and Light.\nThe preference is stored locally for your Windows user.\n\nABOUT\n\nOpenPeripheral {}\nA local desktop for passive inventory and clearly marked simulation.\nCompanion protocol: IPC v1. Service lifetime is managed by this window.\n\nLICENSE\n\nGPL-3.0-only. See LICENSE and third-party-licenses in the distribution.\nSource: github.com/EdwardSoaresJr/openperipheral",
                self.theme.label(),
                env!("CARGO_PKG_VERSION")
            ),
        };
        output.replace('\n', "\r\n")
    }

    fn profile_labels(&self) -> [String; 8] {
        let mut labels = std::array::from_fn(|_| String::new());
        if !self.simulation {
            return labels;
        }
        match self.page {
            2 => {
                labels[0] = if self.profile.fixed {
                    "Mode: Fixed"
                } else {
                    "Mode: Curve"
                }
                .into();
                labels[1] = if self.profile.cpu_source {
                    "Source: CPU"
                } else {
                    "Source: Coolant"
                }
                .into();
                labels[2] = format!("Load: {}", ["Idle", "Gaming", "Stress"][self.profile.load]);
                labels[3] = format!("Pump: {}", PUMPS[self.profile.pump].0);
                if self.profile.fixed {
                    labels[4] = "Fan −5%".into();
                    labels[5] = "Fan +5%".into();
                } else {
                    for (point, label) in ["Low", "Mid", "High"].into_iter().enumerate() {
                        labels[4 + point] = format!("{label}: {}%", self.profile.curve[point]);
                    }
                }
            }
            3 => {
                labels[0] = format!("Effect: {}", EFFECTS[self.profile.effect]);
                labels[1] = "Next color".into();
            }
            4 => {
                labels[0] = "Save profile".into();
                labels[1] = "Load saved".into();
                labels[2] = "Reset demo".into();
            }
            _ => {}
        }
        labels
    }

    fn profile_summary(&self) -> String {
        let source = if self.profile.cpu_source {
            "CPU"
        } else {
            "Coolant"
        };
        let cooling = if self.profile.fixed {
            format!("Fixed fan duty  {}%", self.profile.fixed_percent)
        } else {
            let [low, mid, high] = self.profile.curve;
            let [cold, warm, hot] = self.profile.curve_temperatures();
            format!(
                "Fan curve ({source})  {cold} °C / {low}%  ·  {warm} °C / {mid}%  ·  {hot} °C / {high}%"
            )
        };
        format!(
            "LOCAL PROFILE  [SIMULATED]\n\n{cooling}\nPump  {}\nLighting  {} / {}\n\nSave applies to this Windows user. Load saved restores the last saved profile.",
            PUMPS[self.profile.pump].0, EFFECTS[self.profile.effect], COLORS[self.profile.color].0
        )
    }

    fn change_profile(&mut self, index: usize) {
        if self.profile_labels()[index].is_empty() {
            return;
        }
        match (self.page, index) {
            (2, 0) => self.profile.fixed = !self.profile.fixed,
            (2, 1) => self.profile.cpu_source = !self.profile.cpu_source,
            (2, 2) => self.profile.load = (self.profile.load + 1) % 3,
            (2, 3) => self.profile.pump = (self.profile.pump + 1) % PUMPS.len(),
            (2, 4) if self.profile.fixed => {
                self.profile.fixed_percent = self.profile.fixed_percent.saturating_sub(5).max(20)
            }
            (2, 5) if self.profile.fixed => {
                self.profile.fixed_percent = (self.profile.fixed_percent + 5).min(100)
            }
            (2, 4..=6) => {
                let point = index - 4;
                let minimum = point.checked_sub(1).map_or(20, |i| self.profile.curve[i]);
                let maximum = self.profile.curve.get(point + 1).copied().unwrap_or(100);
                let next = self.profile.curve[point] + 5;
                self.profile.curve[point] = if next > maximum { minimum } else { next };
            }
            (3, 0) => self.profile.effect = (self.profile.effect + 1) % EFFECTS.len(),
            (3, 1) => self.profile.color = (self.profile.color + 1) % COLORS.len(),
            (4, 0) => {
                self.notice_text =
                    if Profile::path().is_some_and(|path| self.profile.save(&path).is_ok()) {
                        "Simulation profile saved.".into()
                    } else {
                        "Could not save the simulation profile.".into()
                    };
            }
            (4, 1) => {
                self.notice_text = if let Some(profile) =
                    Profile::path().and_then(|path| Profile::load(&path).ok())
                {
                    self.profile = profile;
                    "Saved simulation profile loaded.".into()
                } else {
                    "No readable saved simulation profile.".into()
                };
            }
            (4, 2) => self.profile = Profile::default(),
            _ => {}
        }
    }

    fn link_page(&self, lighting: bool) -> String {
        if !self.simulation {
            return if lighting {
                "Physical LINK lighting is unavailable. Enter simulation to preview colors.".into()
            } else {
                let cpu = self
                    .status
                    .as_ref()
                    .and_then(|status| status.independent_cpu_celsius)
                    .map_or_else(|| "Unavailable".into(), |value| format!("{value:.1} °C"));
                let mut heading = format!(
                    "INDEPENDENT CPU TEMPERATURE\n\n{cpu} · OpenLinkHub Sensors, last refresh\n\n"
                );
                if let Some(link) = self
                    .status
                    .as_ref()
                    .and_then(|status| status.physical_link.as_ref())
                {
                    heading.push_str(&physical_link_lines(link, true).join("\n"));
                } else {
                    heading.push_str("LINK COOLING\nPhysical hub telemetry is unavailable. iCUE remains the cooling controller.");
                }
                heading
            };
        }
        let Some(status) = &self.status else {
            return "Waiting for the simulated LINK snapshot.".into();
        };
        let mut lines = vec![
            if lighting {
                "LINK LIGHTING PREVIEW  [SIMULATED]"
            } else {
                "LINK COOLING  [SIMULATED]"
            }
            .to_owned(),
        ];
        let baseline = status
            .link_devices
            .iter()
            .find_map(|device| device.coolant_tenths_c)
            .unwrap_or(291);
        let (coolant, cpu) = self.profile.temperatures(baseline);
        let duty = self.profile.duty(baseline);
        if !lighting {
            let (source, temperature) = if self.profile.cpu_source {
                ("CPU", cpu)
            } else {
                ("Coolant", coolant)
            };
            lines.push(format!(
                "\n{}: {:.1} °C  ·  Fan target: {}% ({})",
                source,
                f32::from(temperature) / 10.0,
                duty,
                if self.profile.fixed { "fixed" } else { "curve" }
            ));
        }
        for device in &status.link_devices {
            lines.push(format!(
                "\nPort {} · Channel {}   {}",
                device.port, device.channel, device.name
            ));
            if lighting {
                lines.push(device.led_count.map_or_else(
                    || "  LED capabilities unavailable".into(),
                    |count| {
                        format!(
                            "  {count} LEDs · {} {} preview",
                            EFFECTS[self.profile.effect], COLORS[self.profile.color].0
                        )
                    },
                ));
            } else if let Some(rpm) = device.fan_rpm {
                lines.push(format!(
                    "  Fan speed        {} RPM",
                    u32::from(rpm) * u32::from(duty) / 45
                ));
            } else if device.pump_rpm.is_some() || device.coolant_tenths_c.is_some() {
                let pump = device.pump_rpm.map_or_else(
                    || "Unavailable".into(),
                    |_| format!("{} RPM", PUMPS[self.profile.pump].1),
                );
                let coolant = device.coolant_tenths_c.map_or_else(
                    || "Unavailable".into(),
                    |_| format!("{:.1} °C", f32::from(coolant) / 10.0),
                );
                lines.push(format!(
                    "  Pump speed       {pump}\n  Coolant          {coolant}"
                ));
            } else {
                lines.push("  Telemetry unavailable".into());
            }
        }
        lines.join("\n")
    }

    fn command(&mut self, id: usize) {
        self.notice_text.clear();
        match id {
            100..=106 => self.page = id - 100,
            REFRESH => self.refresh(),
            EXPORT => {
                if let Some(status) = &self.status
                    && let Some(path) = save_path(self.window)
                {
                    self.notice_text = match client::export(status, &path) {
                        Ok(()) => "Saved sanitized JSON report.".into(),
                        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                            "The destination exists. Choose a new filename.".into()
                        }
                        Err(_) => "Could not save the sanitized report.".into(),
                    };
                }
            }
            SIMULATION if !self.busy => {
                self.simulation = !self.simulation;
                self.status = None;
                self.refresh();
            }
            PROFILE_CONTROL..=217 if self.simulation => self.change_profile(id - PROFILE_CONTROL),
            THEME => {
                self.theme = self.theme.next();
                self.palette = Palette::new(self.theme.dark());
                if Theme::preferences_path().is_none_or(|p| self.theme.save(&p).is_err()) {
                    self.notice_text =
                        "Appearance applied for this session; preference could not be saved."
                            .into();
                }
            }
            _ => {}
        }
        self.render();
    }

    fn close(&mut self) {
        self.request.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn physical_link_lines(snapshot: &client::PhysicalLink, telemetry: bool) -> Vec<String> {
    let age = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| {
            now.as_secs().saturating_sub(snapshot.collected_unix_s)
        });
    let mut lines = vec![
        "LINK HARDWARE SNAPSHOT  ·  CANDIDATE".into(),
        format!("Firmware {}  ·  Sampled {age}s ago", snapshot.firmware),
    ];
    for device in &snapshot.devices {
        lines.push(format!(
            "\nPort {} · Channel {}   {}",
            device.port, device.channel, device.name
        ));
        if telemetry {
            let mut available = false;
            if let Some(rpm) = device.fan_rpm {
                lines.push(format!("  Fan        {rpm} RPM"));
                available = true;
            }
            if let Some(rpm) = device.pump_rpm {
                lines.push(format!("  Pump       {rpm} RPM"));
                available = true;
            }
            if let Some(value) = device.coolant_tenths_c {
                lines.push(format!("  Coolant    {:.1} °C", f32::from(value) / 10.0));
                available = true;
            }
            if !available {
                lines.push("  Telemetry unavailable".into());
            }
        }
    }
    lines
}

impl Drop for App {
    fn drop(&mut self) {
        self.close();
        // SAFETY: Fonts remain owned until closing the window and message loop.
        unsafe {
            DeleteObject(self.font);
            DeleteObject(self.large);
            DeleteObject(self.brand);
            DeleteObject(self.mono);
        }
    }
}

fn make_font(height: i32, face: &str, weight: i32) -> HFONT {
    // SAFETY: Font name is NUL-terminated and all flags are valid GDI values.
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            0,
            wide(face).as_ptr(),
        )
    }
}

fn set(hwnd: HWND, value: &str) {
    // SAFETY: Win32 copies the NUL-terminated UTF-16 text synchronously.
    unsafe {
        SetWindowTextW(hwnd, wide(value).as_ptr());
    }
}

fn save_path(owner: HWND) -> Option<PathBuf> {
    let mut file = vec![0u16; 32768];
    let default = wide("openperipheral-inventory.json");
    file[..default.len()].copy_from_slice(&default);
    let filter = wide("JSON report (*.json)\0*.json\0");
    let ext = wide("json");
    let title = wide("Export sanitized inventory");
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrDefExt: ext.as_ptr(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..OPENFILENAMEW::default()
    };
    // SAFETY: The initialized dialog and all buffers outlive the modal call.
    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        return None;
    }
    let end = file.iter().position(|c| *c == 0)?;
    Some(PathBuf::from(std::ffi::OsString::from_wide(&file[..end])))
}

unsafe extern "system" fn wndproc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: This callback handles pointers placed by CreateWindowExW or storage set below.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            return 1;
        }
        let stored = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<App>;
        if let Some(cell) = stored.as_ref()
            && let Ok(mut app) = cell.try_borrow_mut()
        {
            match message {
                WM_CREATE => {
                    app.initialize(hwnd);
                    return 0;
                }
                WM_SIZE => {
                    app.layout();
                    return 0;
                }
                WM_GETMINMAXINFO => {
                    let info = &mut *(l as *mut MINMAXINFO);
                    info.ptMinTrackSize.x = 700;
                    info.ptMinTrackSize.y = 500;
                    return 0;
                }
                WM_ERASEBKGND => {
                    let mut rect = RECT::default();
                    GetClientRect(hwnd, &mut rect);
                    FillRect(w as HDC, &rect, app.palette.brush);
                    FillRect(
                        w as HDC,
                        &RECT {
                            left: 215,
                            right: 216,
                            ..rect
                        },
                        app.palette.divider,
                    );
                    return 1;
                }
                WM_CTLCOLORSTATIC => {
                    let dc = w as HDC;
                    let child = l as HWND;
                    SetBkMode(dc, TRANSPARENT as i32);
                    SetTextColor(
                        dc,
                        if child == app.connection || child == app.guidance {
                            app.palette.accent
                        } else {
                            app.palette.ink
                        },
                    );
                    return if child == app.body || child == app.aside {
                        app.palette.panel as isize
                    } else {
                        app.palette.brush as isize
                    };
                }
                WM_DRAWITEM => {
                    app.draw_button(&*(l as *const DRAWITEMSTRUCT));
                    return 1;
                }
                WM_COMMAND if l != 0 && (w >> 16) == 0 => {
                    app.command(w & 0xffff);
                    return 0;
                }
                WM_TIMER => {
                    app.handle_update();
                    return 0;
                }
                WM_SETTINGCHANGE => {
                    if matches!(app.theme, Theme::System) {
                        app.palette = Palette::new(app.theme.dark());
                        app.render();
                    }
                }
                WM_DESTROY => {
                    KillTimer(hwnd, 1);
                    PostQuitMessage(0);
                    return 0;
                }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, message, w, l)
    }
}

pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut simulation = false;
    let mut theme = Theme::preferences_path()
        .as_deref()
        .map_or(Theme::System, Theme::load);
    let mut smoke = false;
    let mut size = (1080, 720);
    for arg in args {
        match arg.as_str() {
            "--simulate" => simulation = true,
            "--dark" => theme = Theme::Dark,
            "--light" => theme = Theme::Light,
            "--smoke-window" => smoke = true,
            arg if arg.starts_with("--size=") => {
                let (width, height) = arg[7..].split_once('x').ok_or("expected WIDTHxHEIGHT")?;
                size = (
                    width.parse::<i32>()?.clamp(700, 4096),
                    height.parse::<i32>()?.clamp(500, 2160),
                );
            }
            _ => return Err("unsupported desktop option".into()),
        }
    }
    let context = Box::new(RefCell::new(App::new(simulation, theme, smoke)));
    let class = wide("OpenPeripheralDesktopWindow");
    // SAFETY: Registration and windows live on this UI thread. The boxed context remains stable
    // through dispatch, and RefCell prevents aliasing during reentrant Win32 notifications.
    unsafe {
        let module = GetModuleHandleW(null());
        let definition = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..WNDCLASSW::default()
        };
        if RegisterClassW(&definition) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.as_ptr(),
            wide("OpenPeripheral").as_ptr(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            size.0,
            size.1,
            null_mut(),
            null_mut(),
            module,
            (&*context as *const RefCell<App>).cast::<c_void>(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        UpdateWindow(hwnd);
        let mut message = MSG::default();
        loop {
            match GetMessageW(&mut message, null_mut(), 0, 0) {
                -1 => return Err(io::Error::last_os_error().into()),
                0 => break,
                _ => {
                    if IsDialogMessageW(hwnd, &message) == 0 {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
        }
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
        context.borrow_mut().close();
        if message.wParam != 0 {
            return Err("desktop smoke test failed".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appearance_round_trips_and_overwrites_atomically() {
        let home =
            std::env::temp_dir().join(format!("openperipheral-theme-{}", std::process::id()));
        let path = home.join("appearance-v1.txt");
        assert_eq!(Theme::load(&path).label(), "System");
        for theme in [Theme::Dark, Theme::Light, Theme::System] {
            theme.save(&path).unwrap();
            assert_eq!(Theme::load(&path).label(), theme.label());
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(home).unwrap();
    }
}
