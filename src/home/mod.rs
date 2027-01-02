//! 파인더의 창. 단축키로 부르는 작은 창과 아이콘으로 켠 창이 같은 창 하나를 나눠 쓴다.
mod neat;
mod paint;
mod rows;
mod say;
mod seek;
mod view;

use crate::{engine::*, find::*, list::*, scan::wide, seal, shell::*};
use paint::{Forced, Theme};
pub use paint::{clean, tricky};
pub use say::stamp as stamp_words;
use seek::*;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::Arc,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::*, Ole::*, Threading::*},
        UI::{
            Accessibility::NotifyWinEvent, Controls::*, HiDpi::*, Input::Ime::*,
            Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*,
        },
    },
    core::w,
};

pub const CLASS: *const u16 = w!("HackNyangFinderHome");
const STORE: *const u16 = w!("FinderStore");
const TRAY: u32 = WM_APP + 24;
const SUMMON: u32 = WM_APP + 25;
/// 창이 만든 일은 여기 모았다가 메시지 처리가 끝난 뒤에 한다.
const DO: u32 = WM_APP + 26;
const FAILED: u32 = WM_APP + 27;

pub mod id {
    pub const EDIT: i32 = 10;
    pub const LIST: i32 = 11;
    pub const CHIPS: [i32; 5] = [20, 21, 22, 23, 24];
    pub const SORT: i32 = 25;
    pub const TAB_FIND: i32 = 30;
    pub const TAB_NEAT: i32 = 31;
    pub const TAB_EXPERT: i32 = 32;
    pub const TAB_SETTINGS: i32 = 33;
    pub const PLACES: [i32; 4] = [40, 41, 42, 43];
    pub const WHOLE: i32 = 44;
    pub const BODY: i32 = 45;
    pub const OTHER: i32 = 46;
    pub const START: i32 = 47;
    pub const KEY: i32 = 50;
    pub const AUTO: i32 = 51;
    pub const READY: i32 = 52;
    pub const TRY_WHOLE: i32 = 60;
    pub const TRY_BODY: i32 = 61;
    pub const ROOTS: i32 = 70;
    pub const ADD: i32 = 71;
    pub const REMOVE: i32 = 72;
    pub const TOGGLE: i32 = 73;
    pub const S_KEY: i32 = 74;
    pub const S_AUTO: i32 = 75;
    pub const S_RECENT: i32 = 76;
    pub const S_WAIT: i32 = 77;
    pub const CLEAR: i32 = 78;
    pub const HELP: i32 = 79;
    pub const UNREAD: i32 = 80;
    pub const AGAIN: i32 = 81;
    pub const N_DIR: i32 = 140;
    pub const N_DOWN: i32 = 141;
    pub const N_CARDS: [i32; 4] = [142, 143, 144, 145];
    pub const N_PAST: i32 = 146;
    pub const N_BACK: i32 = 147;
    pub const N_GO: i32 = 148;
    pub const N_ALL: i32 = 149;
    pub const N_STOP: i32 = 150;
    pub const N_RESUME: i32 = 151;
    pub const N_UNDO: i32 = 152;
    pub const N_EMPTY: i32 = 153;
    pub const N_OPEN: i32 = 154;
    pub const N_OK: i32 = 155;
    pub const N_LIST: i32 = 160;
    /// 화면의 글. 화면 읽기 프로그램이 읽도록 표준 글 상자를 쓴다.
    pub const TITLE: i32 = 200;
    pub const LEAD: i32 = 201;
    pub const NOTE: i32 = 202;
    pub const S1: i32 = 203;
    pub const S2: i32 = 204;
    pub const S3: i32 = 205;
    pub const S4: i32 = 206;
    pub const ABOUT: i32 = 207;
    pub const SIZE: i32 = 208;
    pub const N_HEAD: i32 = 210;
    pub const N_LINE: i32 = 211;
    pub const N_WILL: i32 = 212;
}
pub mod act {
    pub const OPEN: i32 = 100;
    pub const REVEAL: i32 = 101;
    pub const COPY: i32 = 102;
    pub const COPY_PATH: i32 = 103;
    pub const CLOSE: i32 = 104;
    pub const MORE: i32 = 105;
    pub const WINDOW: i32 = 106;
    pub const QUIT: i32 = 108;
    pub const PAUSE: i32 = 110;
    pub const FOCUS: i32 = 111;
    pub const DRAG: i32 = 112;
    pub const INSIDE: i32 = 113;
    pub const X: i32 = 114;
    pub const SORTS: i32 = 120;
    pub const KEYS: i32 = 130;
    pub const N_TOGGLE: i32 = 161;
    pub const N_REVEAL: i32 = 162;
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Welcome,
    Key,
    Find,
    Neat,
    Settings,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Settings {
    ready: bool,
    hotkey: usize,
    recent: bool,
    /// 0 아직 안 물음, 1 뒤에서 기다림, 2 끔.
    close: u8,
    opened: Opened,
    sort: u8,
    /// 정리할 폴더. 고르지 않았으면 다운로드다.
    tidy: Option<PathBuf>,
    /// OneDrive 안내를 본 것. 1은 나누기, 2는 보관함.
    cloud_told: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            ready: false,
            hotkey: 0,
            recent: true,
            close: 0,
            opened: Opened::default(),
            sort: 0,
            tidy: None,
            cloud_told: 0,
        }
    }
}

struct App {
    h: HWND,
    dir: PathBuf,
    /// 시험에서 다른 창의 앞에 나서지 않는다.
    behind: bool,
    forced: Forced,
    small: Cell<bool>,
    page: Cell<Page>,
    theme: Cell<Theme>,
    scale: Cell<f32>,
    fonts: Cell<[HFONT; 4]>,
    brushes: Cell<[HBRUSH; 2]>,
    images: Cell<HIMAGELIST>,
    engine: Engine,
    seeker: Seeker,
    peeker: Peeker,
    neat: neat::Neat,
    table: RefCell<neat::Table>,
    set: RefCell<Settings>,
    places: Places,
    ask: RefCell<Arc<Ask>>,
    found: RefCell<Arc<Found>>,
    peek: RefCell<Peek>,
    only: Cell<Only>,
    turn: Cell<u64>,
    /// 마지막으로 보인 답의 순서. 이보다 새 글자를 쳤으면 Enter를 잠깐 미룬다.
    shown: Cell<u64>,
    hurry: Cell<i32>,
    version: Cell<(u64, usize)>,
    asked: Cell<Instant>,
    note: RefCell<Option<(String, Instant)>>,
    status: RefCell<Status>,
    extra: RefCell<Vec<PathBuf>>,
    key_ok: Cell<bool>,
    hold: Cell<u32>,
    queue: RefCell<Vec<i32>>,
    taskbar: u32,
    filling: Cell<bool>,
}
thread_local!(static APP: Cell<Option<&'static App>> = const { Cell::new(None) });
fn app() -> Option<&'static App> {
    APP.with(Cell::get)
}

fn text_of(h: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h);
        let mut b = vec![0u16; n as usize + 1];
        let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as _);
        String::from_utf16_lossy(&b[..n as usize])
    }
}

impl App {
    fn ctl(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(self.h, id) }
    }
    fn set(&self, id: i32, s: &str) {
        let h = self.ctl(id);
        if text_of(h) != s {
            unsafe {
                SetWindowTextW(h, wide(s).as_ptr());
                InvalidateRect(h, null(), 1);
            }
        }
    }
    fn checked(&self, id: i32) -> bool {
        unsafe { SendMessageW(self.ctl(id), BM_GETCHECK, 0, 0) == 1 }
    }
    fn check(&self, id: i32, on: bool) {
        unsafe {
            SendMessageW(self.ctl(id), BM_SETCHECK, on as _, 0);
        }
    }
    fn shared(&self) -> &Arc<Shared> {
        &self.engine.shared
    }
    fn say(&self, s: impl Into<String>) {
        *self.note.borrow_mut() = Some((s.into(), Instant::now()));
        unsafe {
            SetTimer(self.h, 2, 6000, None);
        }
        self.refresh_foot()
    }
    fn save(&self) {
        let raw = serde_json::to_vec(&*self.set.borrow()).unwrap_or_default();
        if self
            .shared()
            .seal()
            .save(&self.dir, "settings.dat", &raw)
            .is_err()
        {
            self.say("설정을 저장하지 못했어요. 디스크 공간을 확인해 주세요.")
        }
    }
    fn picked(&self) -> Option<usize> {
        let n = unsafe {
            SendMessageW(
                self.ctl(id::LIST),
                LVM_GETNEXTITEM,
                usize::MAX,
                LVNI_SELECTED as _,
            )
        };
        (n >= 0 && (n as usize) < self.found.borrow().hits.len()).then_some(n as usize)
    }
    fn pick(&self, n: usize) {
        let item = LVITEMW {
            state: LVIS_SELECTED | LVIS_FOCUSED,
            stateMask: LVIS_SELECTED | LVIS_FOCUSED,
            ..Default::default()
        };
        unsafe {
            let l = self.ctl(id::LIST);
            SendMessageW(l, LVM_SETITEMSTATE, n, &item as *const _ as isize);
            SendMessageW(l, LVM_ENSUREVISIBLE, n, 0);
        }
    }
    fn path(&self) -> Option<PathBuf> {
        self.found.borrow().path(self.picked()?)
    }
    /// 지금 칸에 있는 말로 찾는다.
    fn seek(&self, again: bool) {
        let text = text_of(self.ctl(id::EDIT));
        let mut ask = Ask::new(&text);
        ask.only = self.only.get();
        let set = self.set.borrow();
        ask.sort = [Sort::Best, Sort::Recent, Sort::Name, Sort::Size][set.sort as usize % 4];
        self.asked.set(Instant::now());
        self.turn.set(self.seeker.ask(Want {
            ask,
            opened: set.opened.clone(),
            recent: set.recent,
            again,
        }))
    }
    fn answer(&self) {
        let Some(a) = self.seeker.take() else { return };
        if a.turn != self.turn.get() {
            return;
        }
        let keep = self
            .path()
            .filter(|_| self.shown.get() == a.turn || self.same_ask(&a.ask));
        let top = unsafe { SendMessageW(self.ctl(id::LIST), LVM_GETTOPINDEX, 0, 0) };
        let whole = a.found.whole;
        *self.found.borrow_mut() = a.found.clone();
        *self.ask.borrow_mut() = a.ask;
        self.shown.set(a.turn);
        let n = a.found.hits.len();
        let list = self.ctl(id::LIST);
        unsafe {
            SendMessageW(
                list,
                LVM_SETITEMCOUNT,
                n,
                (LVSICF_NOSCROLL | LVSICF_NOINVALIDATEALL) as _,
            );
        }
        let at = keep
            .as_ref()
            .and_then(|p| (0..n.min(5000)).find(|&i| a.found.path(i).as_ref() == Some(p)));
        if n > 0 {
            match at {
                Some(i) => {
                    let old = self.picked();
                    if old != Some(i) {
                        self.pick(i)
                    }
                }
                None => unsafe {
                    SendMessageW(list, LVM_ENSUREVISIBLE, 0, 0);
                    self.pick(0)
                },
            }
            if at.is_some() && top == 0 {
                unsafe {
                    SendMessageW(list, LVM_ENSUREVISIBLE, 0, 0);
                }
            }
        }
        unsafe {
            InvalidateRect(list, null(), 0);
        }
        self.arrange();
        self.look();
        self.refresh_foot();
        if self.hurry.get() != 0 && (n > 0 || whole) {
            let what = self.hurry.replace(0);
            self.queue(what)
        }
    }
    fn same_ask(&self, a: &Ask) -> bool {
        let b = self.ask.borrow();
        format!("{a:?}") == format!("{b:?}")
    }
    /// 고른 것의 미리보기를 부탁한다.
    fn look(&self) {
        let found = self.found.borrow().clone();
        if let Some(h) = self.picked().and_then(|n| found.hits.get(n)) {
            let (f, r) = found.row(h);
            let path = f.file(r);
            let ext = f.ext(r);
            self.peeker.ask(Look {
                path,
                body: r.body.get().cloned(),
                picture: r.flags & CLOUD == 0 && matches!(ext.as_str(), "png" | "jpg" | "jpeg"),
                ask: self.ask.borrow().clone(),
            })
        }
        self.refresh_side()
    }
    fn queue(&self, what: i32) {
        self.queue.borrow_mut().push(what);
        unsafe {
            PostMessageW(self.h, DO, 0, 0);
        }
    }
    fn refresh_side(&self) {
        let r = self.pixels(self.side_area());
        unsafe {
            InvalidateRect(self.h, &r, 0);
        }
    }
    fn refresh_foot(&self) {
        let mut r = RECT::default();
        unsafe {
            GetClientRect(self.h, &mut r);
            r.top = r.bottom - (view::FOOT * self.scale.get()) as i32;
            InvalidateRect(self.h, &r, 0);
        }
    }
    /// 목록을 만드는 쪽에서 새 소식이 왔다.
    fn news(&self) {
        let now = self.shared().status();
        let v = (self.shared().version(), now.done);
        let old = self.version.replace(v);
        let first = self.status.borrow().loading && !now.loading;
        if !now.notice.is_empty() && self.status.borrow().notice != now.notice {
            self.say(now.notice.clone())
        }
        *self.status.borrow_mut() = now;
        let visible = unsafe { IsWindowVisible(self.h) != 0 };
        if self.page.get() == Page::Settings {
            self.fill_settings()
        }
        if old != v && self.page.get() == Page::Find && (visible || first) {
            // 글자를 읽는 동안에는 너무 자주 다시 찾지 않는다.
            let wait = if old.0 != v.0 { 250 } else { 2500 };
            if first || self.asked.get().elapsed() >= Duration::from_millis(wait) {
                self.seek(true)
            } else {
                unsafe {
                    SetTimer(self.h, 1, wait as _, None);
                }
            }
        }
        self.refresh_foot();
        if self.found.borrow().hits.is_empty() {
            self.arrange()
        }
    }

    fn open(&self, sure: bool) {
        let Some(p) = self.path() else { return };
        let name = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let folder = {
            let f = self.found.borrow();
            self.picked()
                .is_some_and(|n| f.row(&f.hits[n]).1.kind == Kind::Folder)
        };
        let ext = p
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if p.symlink_metadata().is_err() {
            self.say("그사이 파일이 옮겨졌거나 없어졌어요. 다시 확인하고 있어요.");
            self.engine.again();
            return;
        }
        let trick = disguise(&name);
        if !sure && !folder && (runs(&ext) || trick.is_some()) {
            let body = trick.unwrap_or_else(|| {
                "프로그램이나 명령 파일이에요. 누가 만들었는지 아는 파일만 열어 주세요.".into()
            });
            match self.choose(
                "이 파일은 실행돼요. 열까요?",
                &format!("{}\n\n{body}", clean(&name)),
                &["폴더에서 보기", "열기"],
            ) {
                Some(0) => return self.reveal(),
                Some(1) => (),
                _ => return,
            }
        }
        self.remember(&p);
        let h = self.h as usize;
        // Windows가 프로그램을 찾는 동안 창이 멈추지 않게 한다.
        std::thread::spawn(move || {
            if let Err(code) = open(&p) {
                unsafe {
                    PostMessageW(h as _, FAILED, code as _, 0);
                }
            }
        });
        self.dismiss()
    }
    fn remember(&self, p: &Path) {
        self.set.borrow_mut().opened.add(p.into());
        self.save()
    }
    fn reveal(&self) {
        let Some(p) = self.path() else { return };
        if reveal(&p) {
            self.remember(&p);
            self.dismiss()
        } else {
            self.say("폴더를 열지 못했어요. 그사이 옮겨졌을 수 있어요.")
        }
    }
    /// 단축키로 부른 창은 할 일을 마치면 사라진다.
    fn dismiss(&self) {
        if self.small.get() && !self.behind {
            self.hide()
        }
    }
    fn hide(&self) {
        unsafe {
            ShowWindow(self.h, SW_HIDE);
        }
        paint::forget(paint::CAT);
        // 안 쓰는 동안 차지한 기억 공간을 Windows에 돌려준다.
        unsafe {
            SetTimer(self.h, 3, 3000, None);
        }
    }
    fn copy_path(&self) {
        let Some(p) = self.path() else { return };
        let text = wide(&p);
        unsafe {
            use windows_sys::Win32::System::{DataExchange::*, Memory::*};
            let m = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2);
            if m.is_null() {
                return;
            }
            let to = GlobalLock(m).cast::<u16>();
            std::ptr::copy_nonoverlapping(text.as_ptr(), to, text.len());
            GlobalUnlock(m);
            if OpenClipboard(self.h) != 0 {
                EmptyClipboard();
                let ok = !SetClipboardData(CF_UNICODETEXT as _, m).is_null();
                CloseClipboard();
                if ok {
                    self.say("경로를 복사했어요.");
                    return;
                }
            }
            GlobalFree(m);
            self.say("다른 프로그램이 클립보드를 쓰고 있어요. 다시 해 주세요.")
        }
    }

    /// 고른 버튼의 차례. 첫 버튼이 기본이다.
    fn choose(&self, head: &str, body: &str, buttons: &[&str]) -> Option<usize> {
        let (title, head, body) = (wide("파인더"), wide(head), wide(body));
        let texts = buttons.iter().map(|b| wide(*b)).collect::<Vec<_>>();
        let list = texts
            .iter()
            .enumerate()
            .map(|(i, t)| TASKDIALOG_BUTTON {
                nButtonID: 1000 + i as i32,
                pszButtonText: t.as_ptr(),
            })
            .collect::<Vec<_>>();
        let c = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as _,
            hwndParent: self.h,
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION
                | TDF_POSITION_RELATIVE_TO_WINDOW
                | TDF_SIZE_TO_CONTENT,
            pszWindowTitle: title.as_ptr(),
            pszMainInstruction: head.as_ptr(),
            pszContent: body.as_ptr(),
            cButtons: list.len() as _,
            pButtons: list.as_ptr(),
            nDefaultButton: 1000,
            ..Default::default()
        };
        let mut n = 0;
        self.hold.set(self.hold.get() + 1);
        unsafe { TaskDialogIndirect(&c, &mut n, null_mut(), null_mut()) };
        self.hold.set(self.hold.get() - 1);
        (1000..1000 + buttons.len() as i32)
            .contains(&n)
            .then(|| (n - 1000) as usize)
    }
    /// 차례와 말, 체크 여부. 빈 말은 가르는 줄이다.
    fn menu(&self, items: &[(i32, String, bool)], at: Option<POINT>) -> i32 {
        unsafe {
            let m = CreatePopupMenu();
            for (id, s, on) in items {
                if s.is_empty() {
                    AppendMenuW(m, MF_SEPARATOR, 0, null());
                } else {
                    let flag = if *on { MF_CHECKED } else { 0 };
                    AppendMenuW(m, MF_STRING | flag, *id as _, wide(s).as_ptr());
                }
            }
            let mut p = POINT::default();
            match at {
                Some(a) => p = a,
                None => {
                    GetCursorPos(&mut p);
                }
            }
            self.hold.set(self.hold.get() + 1);
            let n = TrackPopupMenu(
                m,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                self.h,
                null(),
            );
            self.hold.set(self.hold.get() - 1);
            DestroyMenu(m);
            n
        }
    }
    fn under(&self, id: i32) -> Option<POINT> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.ctl(id), &mut r) };
        Some(POINT {
            x: r.left,
            y: r.bottom + 2,
        })
    }
    fn more(&self) {
        let mut items = vec![];
        let mut at = self.under(id::EDIT);
        if let Some(n) = self.picked() {
            items.extend([
                (act::OPEN, "열기\tEnter".to_string(), false),
                (act::REVEAL, "폴더에서 보기\tCtrl+Enter".into(), false),
                (act::COPY, "파일 복사\tCtrl+C".into(), false),
                (act::COPY_PATH, "경로 복사\tCtrl+Shift+C".into(), false),
                (act::INSIDE, "이 폴더 안에서 찾기".into(), false),
                (0, String::new(), false),
            ]);
            let mut r = RECT {
                left: LVIR_BOUNDS as _,
                ..Default::default()
            };
            unsafe {
                let l = self.ctl(id::LIST);
                SendMessageW(l, LVM_GETITEMRECT, n, &mut r as *mut _ as isize);
                let mut p = POINT {
                    x: r.left + (64. * self.scale.get()) as i32,
                    y: r.bottom - 4,
                };
                ClientToScreen(l, &mut p);
                at = Some(p)
            }
        }
        if self.small.get() {
            items.push((act::WINDOW, "창으로 크게 보기".into(), false))
        }
        items.extend([
            (id::TAB_NEAT, "정리".to_string(), false),
            (id::TAB_SETTINGS, "설정".into(), false),
            (id::TAB_EXPERT, "전문가 창 열기".into(), false),
            (id::HELP, "도움말".into(), false),
        ]);
        let n = self.menu(&items, at);
        if n != 0 {
            self.queue(n)
        }
    }

    fn add_whole(&self) {
        let mut roots = self.shared().roots();
        for d in drives() {
            if !roots.iter().any(|r| r.path == d) {
                roots.push(Root {
                    path: d,
                    body: false,
                })
            }
        }
        self.engine.set_roots(roots);
        self.say("이 PC의 파일 이름을 목록에 더하고 있어요. 설정에서 뺄 수 있어요.")
    }
    fn can_whole(&self) -> bool {
        let roots = self.shared().roots();
        drives().iter().any(|d| !roots.iter().any(|r| r.path == *d))
    }
    fn can_body(&self) -> bool {
        let r = self.shared().roots();
        !r.is_empty() && r.iter().all(|r| !r.body)
    }

    /// 아이콘으로 켠 창 또는 단축키로 부른 작은 창으로 바꾼다.
    fn shape(&self, small: bool) {
        self.small.set(small);
        unsafe {
            let style = if small { WS_POPUP } else { WS_OVERLAPPEDWINDOW } | WS_CLIPCHILDREN;
            SetWindowLongPtrW(self.h, GWL_STYLE, style as i32 as isize);
            let ex = if small {
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST
            } else {
                WS_EX_APPWINDOW
            };
            SetWindowLongPtrW(self.h, GWL_EXSTYLE, ex as isize);
            let round = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                self.h,
                DWMWA_WINDOW_CORNER_PREFERENCE as _,
                (&raw const round).cast(),
                4,
            );
            // 사용자가 보고 있는 모니터의 가운데 위쪽.
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            let front = GetForegroundWindow();
            let mon = if front.is_null() || front == self.h {
                MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
            } else {
                MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST)
            };
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as _,
                ..Default::default()
            };
            GetMonitorInfoW(mon, &mut mi);
            let (mut dx, mut dy) = (96, 96);
            GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let k = self.forced.scale.unwrap_or(dx as f32 / 96.);
            let (mw, mh) = (
                mi.rcWork.right - mi.rcWork.left,
                mi.rcWork.bottom - mi.rcWork.top,
            );
            let (w, h) = if small { (760., 524.) } else { (1000., 680.) };
            // 안쪽 크기를 기준으로 제목 줄과 테두리를 더한다.
            let mut edge = RECT::default();
            AdjustWindowRectExForDpi(&mut edge, style, 0, ex, dx);
            let (w, h) = (
                ((w * k) as i32 + edge.right - edge.left).min(mw - 16),
                ((h * k) as i32 + edge.bottom - edge.top).min(mh - 16),
            );
            let y = if small { mh * 16 / 100 } else { (mh - h) / 2 };
            let after = if self.behind {
                HWND_BOTTOM
            } else if small {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            SetWindowPos(
                self.h,
                after,
                mi.rcWork.left + (mw - w) / 2,
                mi.rcWork.top + y.min(mh - h),
                w,
                h,
                SWP_FRAMECHANGED | SWP_NOACTIVATE,
            );
            self.rescale(k)
        }
    }
    fn front(&self) {
        unsafe {
            KillTimer(self.h, 3);
            if self.behind {
                ShowWindow(self.h, SW_SHOWNOACTIVATE);
                return;
            }
            ShowWindow(
                self.h,
                if IsIconic(self.h) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(self.h);
            self.focus()
        }
    }
    fn focus(&self) {
        let target = match self.page.get() {
            Page::Find => id::EDIT,
            Page::Welcome => id::START,
            Page::Key => id::READY,
            Page::Settings => id::ROOTS,
            Page::Neat => self.neat_focus(),
        };
        unsafe {
            SetFocus(self.ctl(target));
            if target == id::EDIT {
                SendMessageW(self.ctl(target), EM_SETSEL, 0, -1);
            }
        }
    }
    /// 단축키나 알림 영역의 ‘찾기’.
    fn summon(&self) {
        let seen = unsafe { IsWindowVisible(self.h) != 0 };
        if seen && !self.small.get() {
            return self.front();
        }
        if seen && unsafe { GetForegroundWindow() } == self.h {
            return self.hide();
        }
        if !self.set.borrow().ready {
            return self.window(Page::Welcome);
        }
        // 하다 만 정리는 한 번만 먼저 알린다. 찾기를 계속 가로막지 않는다.
        if self.neat_stuck() && self.page.get() != Page::Neat {
            return self.open_neat();
        }
        unsafe {
            SetWindowTextW(self.ctl(id::EDIT), null());
        }
        self.only.set(Only::All);
        self.check_chips();
        self.go(Page::Find);
        self.shape(true);
        self.seek(false);
        self.front()
    }
    fn window(&self, p: Page) {
        self.go(p);
        if self.small.get() || unsafe { IsWindowVisible(self.h) == 0 } {
            self.shape(false)
        }
        if p == Page::Find {
            self.seek(false)
        }
        self.front()
    }
    fn go(&self, p: Page) {
        self.page.set(p);
        if p == Page::Settings {
            self.fill_settings()
        }
        if p == Page::Neat {
            self.fill_neat()
        }
        self.arrange();
        unsafe {
            InvalidateRect(self.h, null(), 0);
        }
    }
    fn check_chips(&self) {
        let n = match self.only.get() {
            Only::All => 0,
            Only::Kind(Kind::Document) => 1,
            Only::Kind(Kind::Picture) => 2,
            Only::Kind(Kind::Video) => 3,
            Only::Kind(Kind::Folder) => 4,
            _ => 9,
        };
        for (i, c) in id::CHIPS.iter().enumerate() {
            self.check(*c, i == n)
        }
    }
    fn expert(&self) {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut c = std::process::Command::new(exe);
        c.arg("--expert");
        if let Some(d) = DATA.get() {
            c.arg("--data").arg(d);
        }
        if c.spawn().is_err() {
            self.say("전문가 창을 열지 못했어요.")
        }
    }

    fn start(&self) {
        let body = self.checked(id::BODY);
        let mut roots: Vec<Root> = vec![];
        let mut refused = vec![];
        let mut add = |p: &Path, body| match accept(p) {
            Ok(path) => {
                if !roots.iter().any(|r| r.path == path) {
                    roots.push(Root { path, body })
                }
            }
            Err(why) => refused.push(format!("{} — {why}", self.places.say(p))),
        };
        for (i, c) in id::PLACES.iter().enumerate() {
            if self.checked(*c)
                && let Some((_, p)) = self.places.0.get(i)
            {
                add(p, body)
            }
        }
        for p in self.extra.borrow().iter() {
            add(p, body)
        }
        if self.checked(id::WHOLE) {
            for d in drives() {
                add(&d, false)
            }
        }
        if !refused.is_empty() {
            self.choose(
                "이 폴더는 찾을 수 없어요",
                &refused.join("\n"),
                &["알겠어요"],
            );
        }
        if roots.is_empty() {
            self.choose(
                "어디에서 찾을지 골라 주세요",
                "한 곳은 골라야 찾을 수 있어요.",
                &["알겠어요"],
            );
            return;
        }
        self.engine.set_roots(roots);
        self.set.borrow_mut().ready = true;
        self.save();
        self.check(id::AUTO, starts_with_windows());
        self.key_words();
        self.go(Page::Key);
        self.focus()
    }
    fn register(&self, n: usize) -> bool {
        let ok = self.behind || hotkey(self.h, n);
        self.key_ok.set(ok);
        ok
    }
    fn choose_key(&self, from: i32) {
        let now = self.set.borrow().hotkey;
        let items = KEYS
            .iter()
            .enumerate()
            .map(|(i, k)| (act::KEYS + i as i32, k.2.to_string(), i == now))
            .collect::<Vec<_>>();
        let n = self.menu(&items, self.under(from)) - act::KEYS;
        if n < 0 {
            return;
        }
        let n = n as usize;
        if self.register(n) {
            self.set.borrow_mut().hotkey = n;
            self.save()
        } else {
            self.say(format!(
                "{} 다른 프로그램이 쓰고 있어요. 다른 키를 골라 주세요.",
                say::with(KEYS[n].2, "은", "는")
            ));
            let old = self.set.borrow().hotkey;
            self.register(old);
        }
        self.key_words()
    }
    fn autostart(&self, from: i32) {
        let want = self.checked(from);
        if self.behind || start_with_windows(want) {
            return;
        }
        self.check(from, !want);
        self.say("Windows 설정에 적지 못했어요.")
    }

    /// 창을 닫으려 할 때. 처음 한 번만 묻는다.
    fn close(&self) {
        if self.small.get() {
            return self.hide();
        }
        if !self.set.borrow().ready {
            return self.quit();
        }
        let mut how = self.set.borrow().close;
        if how == 0 {
            how = match self.choose(
                "뒤에서 기다릴까요, 끌까요?",
                &format!(
                    "뒤에서 기다리면 {} 눌러 바로 부를 수 있어요. 시계 옆 아이콘에서 언제든 끌 수 있어요.",
                    say::with(KEYS[self.set.borrow().hotkey].2, "을", "를")
                ),
                &["뒤에서 기다리기", "끄기"],
            ) {
                Some(0) => 1,
                Some(1) => 2,
                _ => return,
            };
            self.set.borrow_mut().close = how;
            self.save()
        }
        if how == 1 { self.hide() } else { self.quit() }
    }
    fn quit(&self) {
        unsafe {
            DestroyWindow(self.h);
        }
    }
    fn tray(&self, what: u32) {
        if self.behind {
            return;
        }
        let mut n = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: self.h,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: TRAY,
            ..Default::default()
        };
        let tip = wide(if self.shared().paused() {
            "파인더 · 잠깐 멈춤"
        } else {
            "파인더"
        });
        n.szTip[..tip.len()].copy_from_slice(&tip);
        unsafe {
            LoadIconMetric(GetModuleHandleW(null()), 1 as _, LIM_SMALL, &mut n.hIcon);
            Shell_NotifyIconW(what, &n);
            DestroyIcon(n.hIcon);
        }
    }
    fn tray_menu(&self) {
        unsafe { SetForegroundWindow(self.h) };
        let paused = self.shared().paused();
        let n = self.menu(
            &[
                (act::FOCUS, "찾기".into(), false),
                (act::PAUSE, "잠깐 멈추기".into(), paused),
                (act::QUIT, "끄기".into(), false),
            ],
            None,
        );
        unsafe {
            PostMessageW(self.h, WM_NULL, 0, 0);
        }
        if n != 0 {
            self.queue(n)
        }
    }

    fn act(&self, what: i32) {
        match what {
            act::OPEN | act::REVEAL | act::COPY | act::COPY_PATH
                if self.turn.get() != self.shown.get() =>
            {
                // 방금 친 글자의 결과가 나온 다음에 한다.
                self.hurry.set(what)
            }
            act::OPEN => self.open(false),
            act::REVEAL => self.reveal(),
            act::COPY => {
                if let Some(p) = self.path() {
                    let ok = copy_file(&p);
                    self.say(if ok {
                        "파일을 복사했어요. 붙여 넣을 곳에서 Ctrl+V를 누르세요."
                    } else {
                        "파일을 복사하지 못했어요."
                    })
                }
            }
            act::COPY_PATH => self.copy_path(),
            act::DRAG => {
                if let Some(p) = self.path() {
                    self.hold.set(self.hold.get() + 1);
                    let ok = drag(self.h, &p);
                    self.hold.set(self.hold.get() - 1);
                    if ok {
                        self.dismiss()
                    }
                }
            }
            act::MORE => self.more(),
            act::INSIDE => {
                if let Some(p) = self.path() {
                    let dir = if p.is_dir() {
                        p
                    } else {
                        p.parent().unwrap_or(&p).into()
                    };
                    self.type_in(&format!("경로:\"{}\" ", dir.display()))
                }
            }
            act::WINDOW => {
                self.go(Page::Find);
                self.shape(false);
                self.front()
            }
            act::CLOSE | act::X => {
                let page = self.page.get();
                if what == act::CLOSE && page == Page::Settings {
                    self.go(Page::Find);
                    self.focus()
                } else if what == act::CLOSE && page == Page::Neat {
                    self.neat_back()
                } else {
                    self.close()
                }
            }
            act::QUIT => self.quit(),
            act::PAUSE => {
                let on = !self.shared().paused();
                self.shared().rest(on);
                self.tray(NIM_MODIFY)
            }
            act::FOCUS => self.summon(),
            id::SORT => {
                let now = self.set.borrow().sort;
                let items = ["알맞은 순", "최근 순", "이름 순", "큰 것부터"]
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (act::SORTS + i as i32, s.to_string(), i == now as usize))
                    .collect::<Vec<_>>();
                let n = self.menu(&items, self.under(id::SORT)) - act::SORTS;
                if n >= 0 {
                    self.set.borrow_mut().sort = n as u8;
                    self.save();
                    self.sort_words();
                    self.seek(false)
                }
            }
            id::TAB_FIND => {
                self.go(Page::Find);
                self.seek(true);
                self.focus()
            }
            id::TAB_NEAT => self.open_neat(),
            id::N_DIR..=id::N_OK | act::N_TOGGLE | act::N_REVEAL => self.neat_act(what),
            id::TAB_EXPERT => self.expert(),
            id::TAB_SETTINGS => {
                self.window(Page::Settings);
            }
            id::START => self.start(),
            id::OTHER => {
                self.hold.set(self.hold.get() + 1);
                let p = pick_folder(self.h, "찾을 폴더를 골라 주세요");
                self.hold.set(self.hold.get() - 1);
                if let Some(p) = p {
                    match accept(&p) {
                        Ok(p) => {
                            self.extra.borrow_mut().push(p);
                            self.extra_words()
                        }
                        Err(why) => {
                            self.choose("이 폴더는 찾을 수 없어요", why, &["알겠어요"]);
                        }
                    }
                }
            }
            id::KEY | id::S_KEY => self.choose_key(what),
            id::AUTO | id::S_AUTO => self.autostart(what),
            id::READY => {
                self.go(Page::Find);
                self.seek(false);
                self.focus()
            }
            id::TRY_WHOLE => {
                self.add_whole();
                self.arrange();
                self.focus()
            }
            id::TRY_BODY => {
                let mut r = self.shared().roots();
                for r in &mut r {
                    // 드라이브 전체는 이름만 찾는다.
                    r.body = r.path.parent().is_some()
                }
                self.engine.set_roots(r);
                self.say("문서 속 글자를 읽기 시작했어요.");
                self.arrange();
                self.focus()
            }
            id::ADD => {
                self.hold.set(self.hold.get() + 1);
                let p = pick_folder(self.h, "찾을 폴더를 골라 주세요");
                self.hold.set(self.hold.get() - 1);
                if let Some(p) = p {
                    match accept(&p) {
                        Ok(path) => {
                            let mut r = self.shared().roots();
                            if !r.iter().any(|r| r.path == path) {
                                let body = path.parent().is_some();
                                r.push(Root { path, body });
                                self.engine.set_roots(r)
                            }
                            self.fill_settings()
                        }
                        Err(why) => {
                            self.choose("이 폴더는 찾을 수 없어요", why, &["알겠어요"]);
                        }
                    }
                }
            }
            id::REMOVE | id::TOGGLE => {
                let mut r = self.shared().roots();
                let Some(n) = self.picked_root().filter(|n| *n < r.len()) else {
                    self.say("먼저 위에서 폴더를 골라 주세요.");
                    return;
                };
                if what == id::REMOVE {
                    if r.len() == 1 {
                        self.say("마지막 폴더예요. 모두 지우려면 목록 지우기를 눌러 주세요.");
                        return;
                    }
                    r.remove(n);
                } else {
                    r[n].body = !r[n].body
                }
                self.engine.set_roots(r);
                self.fill_settings()
            }
            id::S_RECENT => {
                self.set.borrow_mut().recent = self.checked(what);
                self.save()
            }
            id::S_WAIT => {
                self.set.borrow_mut().close = if self.checked(what) { 1 } else { 2 };
                self.save()
            }
            id::CLEAR => {
                let sure = self.choose(
                    "목록을 지울까요?",
                    "파인더가 기억한 파일 이름, 문서 글자, 최근에 연 기록을 지워요. 내 파일은 그대로 있어요.\n\n정리를 되돌리는 데 필요한 기록은 남겨 둬요.",
                    &["그대로 두기", "목록 지우기"],
                );
                if sure == Some(1) {
                    self.engine.clear();
                    {
                        let mut s = self.set.borrow_mut();
                        s.ready = false;
                        s.opened = Opened::default()
                    }
                    self.save();
                    self.seek(false);
                    self.go(Page::Welcome);
                    self.focus()
                }
            }
            id::AGAIN => {
                self.engine.again();
                self.say("폴더를 다시 확인하고 있어요.")
            }
            id::UNREAD => {
                self.only.set(Only::Unread);
                self.check_chips();
                unsafe {
                    SetWindowTextW(self.ctl(id::EDIT), null());
                }
                self.go(Page::Find);
                self.seek(false);
                self.focus()
            }
            id::HELP => {
                self.choose(
                    "도움말",
                    "두세 글자만 쳐도 찾아요. 초성(ㄷㅋ)도 되고, 한영 키를 잘못 눌러도 찾아요. 낱말 순서와 띄어쓰기는 상관없어요.\n\n\
                     Enter 열기 · Ctrl+Enter 폴더에서 보기\nCtrl+C 파일 복사 · Ctrl+Shift+C 경로 복사\nTab 더 하기 · Ctrl+1~5 종류 고르기\nF6 다른 곳으로 가기 · Esc 닫기\n\n\
                     더 좁혀 찾기\next:hwp,pdf   size:>100MiB   수정일:최근30일\n본문:도커   경로:수업   -연습   *.pptx",
                    &["알겠어요"],
                );
            }
            n if (act::KEYS - 10..act::KEYS).contains(&n) => (),
            n if id::CHIPS.contains(&n) => {
                let i = (n - id::CHIPS[0]) as usize;
                self.only.set(
                    [
                        Only::All,
                        Only::Kind(Kind::Document),
                        Only::Kind(Kind::Picture),
                        Only::Kind(Kind::Video),
                        Only::Kind(Kind::Folder),
                    ][i],
                );
                self.check_chips();
                self.seek(false)
            }
            _ => (),
        }
    }
    fn type_in(&self, s: &str) {
        unsafe {
            let e = self.ctl(id::EDIT);
            SetWindowTextW(e, wide(s).as_ptr());
            SendMessageW(e, EM_SETSEL, 32000, 32000);
            SetFocus(e);
        }
    }

    /// 창 전체의 키. 참이면 여기서 끝난 것이다.
    fn key(&self, m: &MSG) -> bool {
        if m.message != WM_KEYDOWN || m.wParam == VK_PROCESSKEY as usize {
            return false;
        }
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k as _) < 0 };
        let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
        let focus = unsafe { GetDlgCtrlID(GetFocus()) };
        let at = unsafe { GetDlgCtrlID(m.hwnd) };
        let at = if at == 0 { focus } else { at };
        let find = self.page.get() == Page::Find;
        let core = find && (at == id::EDIT || at == id::LIST);
        let key = m.wParam as u16;
        match key {
            VK_ESCAPE => self.queue(act::CLOSE),
            VK_RETURN if core => {
                unsafe {
                    // 조합 중인 마지막 글자를 먼저 끝낸다.
                    let c = ImmGetContext(m.hwnd);
                    if !c.is_null() {
                        ImmNotifyIME(c, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);
                        ImmReleaseContext(m.hwnd, c);
                    }
                }
                self.queue(if ctrl { act::REVEAL } else { act::OPEN })
            }
            VK_RETURN if at == id::N_LIST => self.queue(act::N_REVEAL),
            VK_SPACE if at == id::N_LIST => self.queue(act::N_TOGGLE),
            VK_RETURN => unsafe {
                SendMessageW(GetFocus(), BM_CLICK, 0, 0);
            },
            VK_TAB if core && !shift && !ctrl => self.queue(act::MORE),
            VK_APPS if core => self.queue(act::MORE),
            VK_F6 | VK_TAB => unsafe {
                let next = GetNextDlgTabItem(self.h, GetFocus(), (shift) as _);
                SetFocus(next);
                if GetDlgCtrlID(next) == id::EDIT {
                    SendMessageW(next, EM_SETSEL, 0, -1);
                }
            },
            VK_F1 => self.queue(id::HELP),
            VK_F5 if find => self.queue(id::AGAIN),
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT if find && at == id::EDIT => {
                let n = self.found.borrow().hits.len();
                if n == 0 {
                    return true;
                }
                let now = self.picked().unwrap_or(0);
                let step = match key {
                    VK_UP | VK_DOWN => 1,
                    _ => unsafe {
                        SendMessageW(self.ctl(id::LIST), LVM_GETCOUNTPERPAGE, 0, 0).max(1) as usize
                    },
                };
                self.pick(if matches!(key, VK_UP | VK_PRIOR) {
                    now.saturating_sub(step)
                } else {
                    (now + step).min(n - 1)
                })
            }
            0x43 if ctrl && core => {
                // 글자를 골라 두었으면 보통의 복사다.
                let (mut a, mut b) = (0u32, 0u32);
                if at == id::EDIT && !shift {
                    unsafe {
                        SendMessageW(
                            m.hwnd,
                            EM_GETSEL,
                            &mut a as *mut _ as usize,
                            &mut b as *mut _ as isize,
                        );
                    }
                }
                if a != b {
                    return false;
                }
                self.queue(if shift { act::COPY_PATH } else { act::COPY })
            }
            0x41 if ctrl && at == id::EDIT => unsafe {
                SendMessageW(m.hwnd, EM_SETSEL, 0, -1);
            },
            0x46 if ctrl && !shift => {
                if find {
                    self.focus()
                } else {
                    self.queue(id::TAB_FIND)
                }
            }
            0x31..=0x35 if ctrl && find => self.queue(id::CHIPS[(key - 0x31) as usize]),
            VK_OEM_COMMA if ctrl => self.queue(id::TAB_SETTINGS),
            _ => return false,
        }
        true
    }
}

static DATA: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
/// 시험용 저장 위치. 전문가 창의 기록도 이 아래에 둔다.
pub fn data() -> Option<&'static PathBuf> {
    DATA.get()
}
fn store() -> Option<PathBuf> {
    DATA.get().cloned().or_else(|| {
        Some(
            crate::memory::location()
                .ok()?
                .with_file_name("HackNyangFinder"),
        )
    })
}
fn stamp(dir: &Path) -> usize {
    let text = dir.to_string_lossy().to_lowercase();
    let d = seal::digest(text.as_bytes()).unwrap_or([1; 32]);
    usize::from_le_bytes(d[..8].try_into().unwrap()) | 1
}

unsafe extern "system" fn same_store(h: HWND, l: LPARAM) -> i32 {
    let want = unsafe { &mut *(l as *mut (usize, HWND)) };
    let mut name = [0u16; 32];
    unsafe {
        let n = GetClassNameW(h, name.as_mut_ptr(), 32) as usize;
        if name[..n]
            .iter()
            .copied()
            .eq("HackNyangFinderHome".encode_utf16())
            && GetPropW(h, STORE) as usize == want.0
        {
            want.1 = h;
            return 0;
        }
    }
    1
}

pub fn run(args: Vec<std::ffi::OsString>) {
    let (mut quiet, mut behind, mut expert) = (false, false, false);
    let mut forced = Forced::default();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.to_string_lossy().as_ref() {
            "--quiet" => quiet = true,
            "--behind" => behind = true,
            "--expert" => expert = true,
            "--data" => {
                if let Some(d) = it.next().and_then(|d| std::path::absolute(d).ok()) {
                    let _ = DATA.set(d);
                }
            }
            "--stage" => {
                if let Some(d) = it.next().and_then(|d| std::path::absolute(d).ok())
                    && DATA.get().is_some()
                {
                    let _ = STAGE.set(d);
                }
            }
            "--look" => {
                for s in it.next().unwrap_or_default().to_string_lossy().split(',') {
                    match s {
                        "dark" => forced.dark = Some(true),
                        "light" => forced.dark = Some(false),
                        "contrast" => forced.contrast = true,
                        _ => forced.scale = s.parse::<f32>().ok().map(|n| (n / 100.).clamp(1., 3.)),
                    }
                }
            }
            _ => (),
        }
    }
    if expert {
        return crate::ui::run();
    }
    let fail = |s: &str| unsafe {
        MessageBoxW(null_mut(), wide(s).as_ptr(), w!("파인더"), MB_ICONWARNING);
    };
    let Some(dir) = store() else {
        return fail("저장할 곳을 찾지 못했어요.");
    };
    if seal::folder(&dir).is_err() {
        return fail("저장할 곳을 만들지 못했어요.");
    }
    let mark = stamp(&dir);
    let Ok(_lock) = seal::claim(&dir) else {
        // 이미 켜져 있으면 그 창을 부른다.
        let mut found: (usize, HWND) = (mark, null_mut());
        unsafe {
            EnumWindows(Some(same_store), &mut found as *mut _ as isize);
            if !found.1.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(found.1, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(found.1, SUMMON, 0, 0);
            } else if !quiet {
                fail("파인더가 이미 켜지는 중이에요.")
            }
        }
        return;
    };
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(null());
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as _,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES,
        });
        let instance = GetModuleHandleW(null());
        let (mut big, mut little) = (null_mut(), null_mut());
        LoadIconMetric(instance, 1 as _, LIM_LARGE, &mut big);
        LoadIconMetric(instance, 1 as _, LIM_SMALL, &mut little);
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as _,
            style: CS_DROPSHADOW,
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: big,
            hIconSm: little,
            ..Default::default()
        });
        let h = CreateWindowExW(
            0,
            CLASS,
            w!("파인더"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            0,
            0,
            800,
            600,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        SetPropW(h, STORE, mark as _);
        view::create(h);
        let engine = match Engine::start(&dir, h as usize, behind) {
            Ok(e) => e,
            Err(_) => return fail("저장할 곳을 열지 못했어요."),
        };
        let set = engine
            .shared
            .seal()
            .load(&dir, "settings.dat", 4 << 20)
            .ok()
            .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
            .unwrap_or_default();
        let s = engine.shared.clone();
        let app: &'static App = Box::leak(Box::new(App {
            h,
            dir: dir.clone(),
            behind,
            forced,
            small: Cell::new(false),
            page: Cell::new(if set.ready { Page::Find } else { Page::Welcome }),
            theme: Cell::new(Theme::now(forced)),
            scale: Cell::new(0.),
            fonts: Cell::new([null_mut(); 4]),
            brushes: Cell::new([null_mut(); 2]),
            images: Cell::new(0),
            seeker: Seeker::new(h as usize, s.clone()),
            peeker: Peeker::new(h as usize, s.clone()),
            neat: neat::Neat::new(h as usize, &dir, s),
            table: Default::default(),
            engine,
            places: Places::now(),
            ask: Default::default(),
            found: Default::default(),
            peek: Default::default(),
            only: Cell::new(Only::All),
            turn: Cell::new(0),
            shown: Cell::new(0),
            hurry: Cell::new(0),
            version: Cell::new((0, 0)),
            asked: Cell::new(Instant::now()),
            note: RefCell::new(None),
            status: RefCell::new(Status {
                loading: true,
                ..Default::default()
            }),
            extra: Default::default(),
            key_ok: Cell::new(true),
            hold: Cell::new(0),
            queue: Default::default(),
            taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
            filling: Cell::new(false),
            set: RefCell::new(set),
        }));
        APP.with(|a| a.set(Some(app)));
        app.dress();
        app.first_words();
        let ready = app.set.borrow().ready;
        let key = app.set.borrow().hotkey;
        if !app.register(key) {
            app.say(format!(
                "{} 다른 프로그램이 쓰고 있어요. 설정에서 다른 키를 골라 주세요.",
                say::with(KEYS[key].2, "은", "는")
            ))
        }
        app.key_words();
        app.tray(NIM_ADD);
        if !quiet || !ready {
            app.window(app.page.get())
        } else {
            app.shape(true);
            app.hide()
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if !app.key(&m) {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            loop {
                let next = {
                    let mut q = app.queue.borrow_mut();
                    if q.is_empty() {
                        None
                    } else {
                        Some(q.remove(0))
                    }
                };
                match next {
                    Some(n) if IsWindow(h) != 0 => app.act(n),
                    _ => break,
                }
            }
        }
        UnregisterHotKey(h, 1);
        // 엔진이 목록을 디스크에 남길 때까지 기다린 뒤 끝낸다.
        app.neat.stop();
        let e = &app.engine as *const Engine as *mut Engine;
        (*e).stop();
        paint::close();
        OleUninitialize();
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let Some(a) = app() else {
        return unsafe { DefWindowProcW(h, m, w, l) };
    };
    unsafe {
        match m {
            WM_PAINT => a.paint(),
            WM_ERASEBKGND => return 1,
            WM_SIZE => {
                a.arrange();
                InvalidateRect(h, null(), 0);
            }
            WM_GETMINMAXINFO => {
                let k = a.scale.get().max(1.);
                let i = &mut *(l as *mut MINMAXINFO);
                i.ptMinTrackSize = POINT {
                    x: (640. * k) as i32,
                    y: (470. * k) as i32,
                }
            }
            WM_DPICHANGED if a.forced.scale.is_none() => {
                let r = &*(l as *const RECT);
                SetWindowPos(
                    h,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                a.rescale((w & 0xffff) as f32 / 96.)
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                a.dress();
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let t = a.theme.get();
                let edit = m == WM_CTLCOLOREDIT;
                let soft = matches!(
                    GetDlgCtrlID(l as _),
                    id::LEAD | id::NOTE | id::ABOUT | id::SIZE | id::N_LINE
                );
                SetTextColor(w as _, Theme::gdi(if soft { t.soft } else { t.text }));
                SetBkColor(w as _, Theme::gdi(if edit { t.field } else { t.back }));
                return a.brushes.get()[edit as usize] as _;
            }
            WM_COMMAND => {
                let (id, code) = ((w & 0xffff) as i32, (w >> 16) as u32);
                if id == id::EDIT {
                    if code == EN_CHANGE {
                        a.hurry.set(0);
                        a.seek(false);
                    }
                } else if code == BN_CLICKED && id != 2 && id != 1 {
                    a.queue(id)
                }
            }
            WM_NOTIFY => return a.notify(l),
            WM_TIMER => {
                KillTimer(h, w);
                match w {
                    1 => a.seek(true),
                    2 => {
                        a.note.replace(None);
                        a.refresh_foot()
                    }
                    3 if IsWindowVisible(h) == 0 => {
                        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
                    }
                    _ => (),
                }
            }
            WM_ACTIVATE => {
                if w & 0xffff == WA_INACTIVE as usize {
                    if a.small.get() && a.hold.get() == 0 && !a.behind && IsWindowVisible(h) != 0 {
                        a.hide()
                    }
                } else if a.page.get() == Page::Find {
                    SetFocus(a.ctl(id::EDIT));
                }
            }
            WM_HOTKEY => a.summon(),
            CHANGED => a.news(),
            neat::NEAT => a.neat_news(),
            FOUND => a.answer(),
            PEEKED => {
                if let Some(p) = a.peeker.take() {
                    if let Some(i) = &p.picture {
                        paint::thumb(&i.0, i.1, i.2)
                    }
                    a.peek.replace(p);
                    a.refresh_side()
                }
            }
            FAILED => a.say(match w as u32 {
                ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => {
                    "그사이 파일이 옮겨졌거나 없어졌어요."
                }
                ERROR_NO_ASSOCIATION => {
                    "이 파일을 여는 프로그램이 없어요. 폴더에서 보기로 확인해 주세요."
                }
                ERROR_ACCESS_DENIED => "이 파일을 열 권한이 없어요.",
                _ => "Windows가 파일을 열지 못했어요.",
            }),
            SUMMON => {
                let p = if a.set.borrow().ready {
                    Page::Find
                } else {
                    Page::Welcome
                };
                a.window(p)
            }
            TRAY => match l as u32 & 0xffff {
                WM_LBUTTONUP => a.queue(act::FOCUS),
                WM_RBUTTONUP | WM_CONTEXTMENU => a.tray_menu(),
                _ => (),
            },
            DO => (),
            WM_CLOSE => a.queue(act::X),
            WM_QUERYENDSESSION => return 1,
            WM_DESTROY => {
                a.tray(NIM_DELETE);
                PostQuitMessage(0)
            }
            _ if m == a.taskbar && m != 0 => a.tray(NIM_ADD),
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    0
}
