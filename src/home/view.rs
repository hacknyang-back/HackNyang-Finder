//! 창 안의 배치, 표준 컨트롤 만들기, 그리기.
use super::{paint::*, rows::*, *};

pub const FOOT: f32 = 38.;
const TABS: f32 = 52.;
const SS_CENTER: u32 = 1;
const SS_NOPREFIX: u32 = 0x80;

pub fn create(h: HWND) {
    let push = BS_PUSHBUTTON as u32;
    let (check, radio) = (BS_AUTOCHECKBOX as u32, BS_AUTORADIOBUTTON as u32);
    let make = |class: *const u16, text: &str, style: u32, ex: u32, id: i32| unsafe {
        CreateWindowExW(
            ex,
            class,
            wide(text).as_ptr(),
            WS_CHILD | style,
            0,
            0,
            0,
            0,
            h,
            id as _,
            GetModuleHandleW(null()),
            null(),
        )
    };
    let button = |text: &str, kind: u32, id: i32| {
        let group = if kind == radio && id != id::CHIPS[0] {
            0
        } else {
            WS_GROUP
        };
        let stop = if kind == radio && id != id::CHIPS[0] {
            0
        } else {
            WS_TABSTOP
        };
        make(w!("BUTTON"), text, kind | group | stop, 0, id)
    };
    let label = |text: &str, id: i32| {
        make(
            w!("STATIC"),
            text,
            if id < id::S1 {
                SS_CENTER | SS_NOPREFIX
            } else {
                SS_NOPREFIX
            },
            0,
            id,
        )
    };
    for (s, n) in [
        ("찾기", id::TAB_FIND),
        ("정리", id::TAB_NEAT),
        ("전문가", id::TAB_EXPERT),
        ("설정", id::TAB_SETTINGS),
    ] {
        button(s, push, n);
    }
    // 입력칸의 이름. 보이지 않지만 화면 읽기 프로그램이 읽는다.
    label("찾을 말", 190);
    let edit = make(
        w!("EDIT"),
        "",
        WS_TABSTOP | WS_GROUP | ES_AUTOHSCROLL as u32,
        0,
        id::EDIT,
    );
    unsafe {
        SendMessageW(edit, EM_SETLIMITTEXT, 1000, 0);
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            1,
            w!("파일 이름이나 안에 쓴 말") as isize,
        );
    }
    for (s, n) in ["전체", "문서", "그림", "영상", "폴더"]
        .into_iter()
        .zip(id::CHIPS)
    {
        button(s, radio, n);
    }
    button("알맞은 순", push, id::SORT);
    let style = LVS_REPORT
        | LVS_OWNERDATA
        | LVS_NOCOLUMNHEADER
        | LVS_SINGLESEL
        | LVS_SHOWSELALWAYS
        | LVS_SHAREIMAGELISTS;
    for (name, n, owner) in [
        ("찾은 파일", id::LIST, true),
        ("찾을 폴더", id::ROOTS, false),
        ("정리 목록", id::N_LIST, true),
    ] {
        let l = make(
            WC_LISTVIEWW,
            name,
            WS_TABSTOP | WS_GROUP | if owner { style } else { style & !LVS_OWNERDATA },
            0,
            n,
        );
        unsafe {
            SendMessageW(
                l,
                LVM_SETEXTENDEDLISTVIEWSTYLE,
                0,
                (LVS_EX_DOUBLEBUFFER | LVS_EX_FULLROWSELECT) as _,
            );
            let c = LVCOLUMNW {
                mask: LVCF_WIDTH,
                cx: 100,
                ..Default::default()
            };
            SendMessageW(l, LVM_INSERTCOLUMNW, 0, &c as *const _ as isize);
        }
    }
    button("이 PC 전체에서 찾기", push, id::TRY_WHOLE);
    button("문서 속 글자에서 찾기", push, id::TRY_BODY);
    label("어디에서 찾을까요?", id::TITLE);
    label("", id::LEAD);
    for (s, n) in ["바탕화면", "문서", "다운로드", "사진"]
        .into_iter()
        .zip(id::PLACES)
    {
        button(s, check, n);
    }
    button("이 PC 전체 (파일 이름만)", check, id::WHOLE);
    button("+ 다른 폴더", push, id::OTHER);
    button("문서 속 글자도 찾기", check, id::BODY);
    label("", id::NOTE);
    button("시작", push, id::START);
    button("다른 키 고르기", push, id::KEY);
    button("Windows를 켤 때 함께 시작", check, id::AUTO);
    button("찾으러 가기", push, id::READY);
    label("찾을 폴더", id::S1);
    button("폴더 더하기", push, id::ADD);
    button("빼기", push, id::REMOVE);
    button("글자도 찾기 켜고 끄기", push, id::TOGGLE);
    button("다시 확인", push, id::AGAIN);
    label("부르기", id::S2);
    button("", push, id::S_KEY);
    button("Windows를 켤 때 함께 시작", check, id::S_AUTO);
    button("창을 닫으면 뒤에서 기다리기", check, id::S_WAIT);
    label("보이기", id::S3);
    button("아무것도 안 쳤을 때 최근 파일 보이기", check, id::S_RECENT);
    label("목록", id::S4);
    label("", id::SIZE);
    button("못 읽은 문서 보기", push, id::UNREAD);
    button("목록 지우기", push, id::CLEAR);
    button("도움말", push, id::HELP);
    label("", id::N_HEAD);
    label("", id::N_LINE);
    label("", id::N_WILL);
    for (s, n) in [
        ("다운로드 살펴보기", id::N_DOWN),
        ("다른 폴더", id::N_DIR),
        ("", id::N_CARDS[0]),
        ("", id::N_CARDS[1]),
        ("", id::N_CARDS[2]),
        ("", id::N_CARDS[3]),
        ("이어서", id::N_RESUME),
        ("되돌리기", id::N_UNDO),
        ("보관함 비우기", id::N_EMPTY),
        ("보관함 폴더 열기", id::N_OPEN),
        ("지난 정리와 보관함", id::N_PAST),
        ("모두 빼기", id::N_ALL),
        ("치우기", id::N_GO),
        ("그만하기", id::N_STOP),
        ("확인", id::N_OK),
        ("뒤로", id::N_BACK),
    ] {
        button(s, push, n);
    }
    label(
        &format!(
            "파인더 {} · HackNyang Finder\n예전 이름: 검색냥 · Apache-2.0",
            env!("CARGO_PKG_VERSION")
        ),
        id::ABOUT,
    );
}

pub struct Plan<'a> {
    a: &'a App,
    shown: RefCell<Vec<i32>>,
}
impl Plan<'_> {
    pub fn put(&self, id: i32, r: Area) {
        self.shown.borrow_mut().push(id);
        let p = self.a.pixels(r);
        unsafe {
            let h = self.a.ctl(id);
            let mut old = RECT::default();
            GetWindowRect(h, &mut old);
            MapWindowPoints(null_mut(), self.a.h, (&raw mut old).cast(), 2);
            let same =
                (old.left, old.top, old.right, old.bottom) == (p.left, p.top, p.right, p.bottom);
            let seen = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
            if !same || !seen {
                SetWindowPos(
                    h,
                    null_mut(),
                    p.left,
                    p.top,
                    p.right - p.left,
                    p.bottom - p.top,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                InvalidateRect(h, null(), 0);
            }
        }
    }
}

impl App {
    pub fn pixels(&self, a: Area) -> RECT {
        let k = self.scale.get().max(0.1);
        RECT {
            left: (a.x * k).round() as _,
            top: (a.y * k).round() as _,
            right: ((a.x + a.w) * k).round() as _,
            bottom: ((a.y + a.h) * k).round() as _,
        }
    }
    fn room(&self) -> (f32, f32) {
        let mut r = RECT::default();
        unsafe { GetClientRect(self.h, &mut r) };
        let k = self.scale.get().max(0.1);
        (r.right as f32 / k, r.bottom as f32 / k)
    }
    fn top(&self) -> f32 {
        if self.small.get() { 0. } else { TABS }
    }
    fn narrow(&self) -> bool {
        self.room().0 < 700.
    }
    fn list_area(&self) -> Area {
        let (w, h) = self.room();
        let y = self.top() + 104.;
        let all = h - y - FOOT;
        if self.narrow() {
            area(0., y, w, (all * 0.6).max(120.).min(all))
        } else {
            area(0., y, (w * 0.6).round(), all)
        }
    }
    pub fn side_area(&self) -> Area {
        let (w, h) = self.room();
        let l = self.list_area();
        if self.narrow() {
            area(0., l.y + l.h, w, (h - FOOT - l.y - l.h).max(0.))
        } else {
            area(l.w, l.y, w - l.w, l.h)
        }
    }
    pub fn rescale(&self, k: f32) {
        let k = self.forced.scale.unwrap_or(k);
        if (self.scale.get() - k).abs() > 0.001 {
            self.scale.set(k);
            unsafe {
                for f in self.fonts.replace([
                    font(15., k, 400),
                    font(21., k, 400),
                    font(25., k, 700),
                    font(16., k, 700),
                ]) {
                    DeleteObject(f);
                }
                let images = ImageList_Create(1, (ROW * k) as i32, ILC_COLOR, 1, 1);
                for l in [id::LIST, id::ROOTS, id::N_LIST] {
                    SendMessageW(
                        self.ctl(l),
                        LVM_SETIMAGELIST,
                        LVSIL_SMALL as _,
                        images as isize,
                    );
                }
                ImageList_Destroy(self.images.replace(images));
                let [body, edit, title, head] = self.fonts.get();
                let mut c = GetWindow(self.h, GW_CHILD);
                while !c.is_null() {
                    let f = match GetDlgCtrlID(c) {
                        id::EDIT => edit,
                        id::TITLE | id::N_HEAD => title,
                        id::S1 | id::S2 | id::S3 | id::S4 => head,
                        _ => body,
                    };
                    SendMessageW(c, WM_SETFONT, f as _, 0);
                    c = GetWindow(c, GW_HWNDNEXT);
                }
            }
        }
        self.arrange();
        unsafe {
            InvalidateRect(self.h, null(), 0);
        }
    }
    /// 색을 Windows에 맞춘다.
    pub fn dress(&self) {
        let t = Theme::now(self.forced);
        self.theme.set(t);
        unsafe {
            for b in self.brushes.replace([
                CreateSolidBrush(Theme::gdi(t.back)),
                CreateSolidBrush(Theme::gdi(t.field)),
            ]) {
                DeleteObject(b);
            }
            let dark = t.dark as i32;
            DwmSetWindowAttribute(
                self.h,
                DWMWA_USE_IMMERSIVE_DARK_MODE as _,
                (&raw const dark).cast(),
                4,
            );
            let line = Theme::gdi(t.line);
            DwmSetWindowAttribute(self.h, DWMWA_BORDER_COLOR as _, (&raw const line).cast(), 4);
            let caption = Theme::gdi(t.back);
            DwmSetWindowAttribute(
                self.h,
                DWMWA_CAPTION_COLOR as _,
                (&raw const caption).cast(),
                4,
            );
            for l in [id::LIST, id::ROOTS, id::N_LIST] {
                let h = self.ctl(l);
                SetWindowTheme(
                    h,
                    if t.dark && (!t.contrast || self.forced.contrast) {
                        w!("DarkMode_Explorer")
                    } else {
                        w!("Explorer")
                    },
                    null(),
                );
                let back = Theme::gdi(t.back) as isize;
                SendMessageW(h, LVM_SETBKCOLOR, 0, back);
                SendMessageW(h, LVM_SETTEXTBKCOLOR, 0, back);
                SendMessageW(h, LVM_SETTEXTCOLOR, 0, Theme::gdi(t.text) as isize);
            }
            RedrawWindow(
                self.h,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_ERASE,
            );
        }
    }
    pub fn first_words(&self) {
        for (i, c) in id::PLACES.iter().enumerate() {
            self.check(*c, i < 3)
        }
        self.check(id::BODY, true);
        self.check_chips();
        self.sort_words();
        self.extra_words();
    }
    pub fn extra_words(&self) {
        let n = self
            .extra
            .borrow()
            .iter()
            .map(|p| self.places.say(p))
            .collect::<Vec<_>>();
        self.set(
            id::NOTE,
            &if n.is_empty() {
                "목록은 이 PC에만 저장해요. 언제든 지울 수 있어요.".to_string()
            } else {
                format!("더한 폴더: {}\n목록은 이 PC에만 저장해요.", n.join(", "))
            },
        )
    }
    pub fn sort_words(&self) {
        self.set(
            id::SORT,
            ["알맞은 순", "최근 순", "이름 순", "큰 것부터"][self.set.borrow().sort as usize % 4],
        )
    }
    pub fn key_words(&self) {
        let n = self.set.borrow().hotkey;
        let name = KEYS[n.min(KEYS.len() - 1)].2;
        let ok = self.key_ok.get();
        let used = n + 1 < KEYS.len();
        self.set(
            id::S_KEY,
            &if !used {
                "단축키 안 씀".to_string()
            } else if ok {
                format!("단축키  {name}")
            } else {
                format!("{name} · 다른 프로그램이 쓰는 중")
            },
        );
        if self.page.get() == Page::Key || self.page.get() == Page::Welcome {
            self.set(
                id::LEAD,
                &if !used {
                    "단축키 없이 시계 옆 아이콘으로 부를 수 있어요.".to_string()
                } else if ok {
                    format!("{name}\n어디서나 이 키를 누르면 파인더가 나와요.")
                } else {
                    format!("{name}\n이 키는 다른 프로그램이 쓰고 있어요. 다른 키를 골라 주세요.")
                },
            )
        }
    }
    pub fn picked_root(&self) -> Option<usize> {
        let n = unsafe {
            SendMessageW(
                self.ctl(id::ROOTS),
                LVM_GETNEXTITEM,
                usize::MAX,
                LVNI_SELECTED as _,
            )
        };
        (n >= 0).then_some(n as usize)
    }
    pub fn fill_settings(&self) {
        let roots = self.shared().roots();
        let s = self.status.borrow().clone();
        let list = self.ctl(id::ROOTS);
        let rows = roots
            .iter()
            .map(|r| {
                format!(
                    "{}, {}{}",
                    self.places.say(&r.path),
                    if r.body {
                        "이름과 글자"
                    } else {
                        "이름만"
                    },
                    if s.offline.contains(&r.path) {
                        ", 연결되지 않음"
                    } else {
                        ""
                    }
                )
            })
            .collect::<Vec<_>>();
        if self.filling.replace(true) {
            return;
        }
        unsafe {
            let n = SendMessageW(list, LVM_GETITEMCOUNT, 0, 0) as usize;
            for i in rows.len()..n {
                SendMessageW(list, LVM_DELETEITEM, n - 1 - (i - rows.len()), 0);
            }
            for (i, r) in rows.iter().enumerate() {
                let t = wide(r);
                let item = LVITEMW {
                    mask: LVIF_TEXT,
                    iItem: i as _,
                    pszText: t.as_ptr().cast_mut(),
                    ..Default::default()
                };
                SendMessageW(
                    list,
                    if i < n { LVM_SETITEMW } else { LVM_INSERTITEMW },
                    0,
                    &item as *const _ as isize,
                );
            }
        }
        self.filling.set(false);
        let set = self.set.borrow();
        self.check(id::S_RECENT, set.recent);
        self.check(id::S_WAIT, set.close == 1);
        drop(set);
        self.check(id::S_AUTO, !self.behind && starts_with_windows());
        self.key_words();
        let mut words = format!(
            "{} · 디스크 {} · {}",
            say::progress(&s, self.shared().paused()),
            say::size(self.shared().bytes()),
            say::unread(&s)
        );
        if s.cloud > 0 {
            words += &format!(
                " 아직 내려받지 않은 파일 {}개는 이름만 찾아요.",
                say::many(s.cloud)
            )
        }
        if s.denied > 0 {
            words += &format!(" 권한이 없어 못 본 폴더 {}개.", say::many(s.denied))
        }
        self.set(id::SIZE, &words)
    }

    pub fn arrange(&self) {
        if self.scale.get() == 0. {
            return;
        }
        let (w, h) = self.room();
        let p = Plan {
            a: self,
            shown: RefCell::new(vec![]),
        };
        let y = self.top();
        if !self.small.get() && !matches!(self.page.get(), Page::Welcome | Page::Key) {
            p.put(id::TAB_FIND, area(16., 8., 76., 36.));
            p.put(id::TAB_NEAT, area(96., 8., 76., 36.));
            p.put(id::TAB_EXPERT, area(176., 8., 88., 36.));
            p.put(id::TAB_SETTINGS, area(w - 92., 8., 76., 36.));
        }
        match self.page.get() {
            Page::Find => {
                p.put(id::EDIT, area(56., y + 17., w - 76., 30.));
                let mut x = 16.;
                for c in id::CHIPS {
                    p.put(c, area(x, y + 62., 58., 32.));
                    x += 62.
                }
                p.put(id::SORT, area(w - 132., y + 62., 116., 32.));
                if self.found.borrow().hits.is_empty() {
                    let a = self.empty_area();
                    let (whole, body) = (self.can_whole(), self.can_body());
                    if self.empty_kind() == 2 {
                        let (bw, gap) = (196., 10.);
                        let n = whole as i32 + body as i32;
                        let mut x = (w - bw * n as f32 - gap * (n - 1).max(0) as f32) / 2.;
                        for (id, on) in [(id::TRY_WHOLE, whole), (id::TRY_BODY, body)] {
                            if on {
                                p.put(id, area(x, a.y + a.h, bw, 40.));
                                x += bw + gap
                            }
                        }
                    }
                } else {
                    p.put(id::LIST, self.list_area());
                    self.fit_column(id::LIST)
                }
            }
            Page::Welcome => {
                let cat = (h - 404.).clamp(56., 210.);
                let mut y = ((h - cat - 372.) / 2.).max(8.) + cat + 12.;
                let x = (w - 480.) / 2.;
                p.put(id::TITLE, area(x, y, 480., 40.));
                y += 58.;
                for (i, (c, cw)) in id::PLACES.iter().zip([118., 88., 118., 88.]).enumerate() {
                    let at = [0., 126., 222., 348.][i];
                    p.put(*c, area(x + 26. + at, y, cw, 36.));
                }
                y += 42.;
                p.put(id::WHOLE, area(x + 26., y, 232., 36.));
                p.put(id::OTHER, area(x + 290., y, 132., 36.));
                y += 52.;
                p.put(id::BODY, area(x + 26., y, 232., 36.));
                y += 44.;
                p.put(id::NOTE, area(x - 20., y, 520., 46.));
                y += 56.;
                p.put(id::START, area((w - 180.) / 2., y, 180., 46.));
            }
            Page::Key => {
                let y = (h - 330.) / 2.;
                let x = (w - 520.) / 2.;
                p.put(id::TITLE, area(x, y, 520., 40.));
                p.put(id::LEAD, area(x, y + 62., 520., 56.));
                p.put(id::KEY, area((w - 160.) / 2., y + 130., 160., 38.));
                p.put(id::AUTO, area((w - 230.) / 2., y + 192., 230., 36.));
                p.put(id::READY, area((w - 180.) / 2., y + 256., 180., 46.));
            }
            Page::Neat => {
                self.arrange_neat(&p, w, y, h);
                self.fit_column(id::N_LIST)
            }
            Page::Settings => {
                // 배율 200%의 낮은 화면에도 다 들어가게 두 단으로 나눈다.
                let col = ((w - 88.) / 2.).min(430.);
                let x = (w - col * 2. - 40.) / 2.;
                let x2 = x + col + 40.;
                let (y, low) = (y + 16., h - 16.);
                let flow = |ids: &[(i32, f32)], x: f32, mut y: f32, put: bool| {
                    let mut at = 0.;
                    for &(id, bw) in ids {
                        if at > 0. && at + bw > col {
                            at = 0.;
                            y += 42.
                        }
                        if put {
                            p.put(id, area(x + at, y, bw.min(col), 36.))
                        }
                        at += bw + 8.
                    }
                    y + 36.
                };
                let tools = [
                    (id::ADD, 118.),
                    (id::REMOVE, 72.),
                    (id::AGAIN, 104.),
                    (id::TOGGLE, 200.),
                ];
                let store = [(id::UNREAD, 158.), (id::CLEAR, 112.)];
                let fixed = 32.
                    + 10.
                    + flow(&tools, x, 0., false)
                    + 18.
                    + 30.
                    + 72.
                    + flow(&store, x, 0., false);
                let list = (low - y - fixed).clamp(ROW, ROW * 5.);
                p.put(id::S1, area(x, y, col, 26.));
                p.put(id::ROOTS, area(x, y + 32., col, list));
                self.fit_column(id::ROOTS);
                let mut ly = flow(&tools, x, y + 42. + list, true) + 18.;
                p.put(id::S4, area(x, ly, col, 26.));
                ly += 30.;
                p.put(id::SIZE, area(x, ly, col, 64.));
                flow(&store, x, ly + 72., true);

                p.put(id::S2, area(x2, y, col, 26.));
                let mut ry = y + 32.;
                p.put(id::S_KEY, area(x2, ry, col.min(300.), 36.));
                ry += 44.;
                for c in [id::S_AUTO, id::S_WAIT] {
                    p.put(c, area(x2, ry, col.min(300.), 36.));
                    ry += 38.
                }
                ry += 18.;
                p.put(id::S3, area(x2, ry, col, 26.));
                ry += 30.;
                p.put(id::S_RECENT, area(x2, ry, col.min(320.), 36.));
                ry += 54.;
                p.put(id::HELP, area(x2, ry, 84., 36.));
                p.put(id::ABOUT, area(x2, ry + 50., col, 46.))
            }
        }
        let shown = p.shown.take();
        unsafe {
            let focus = GetFocus();
            let mut c = GetWindow(self.h, GW_CHILD);
            while !c.is_null() {
                if !shown.contains(&GetDlgCtrlID(c))
                    && GetWindowLongPtrW(c, GWL_STYLE) as u32 & WS_VISIBLE != 0
                {
                    ShowWindow(c, SW_HIDE);
                    if c == focus && self.page.get() == Page::Find {
                        SetFocus(self.ctl(id::EDIT));
                    }
                }
                c = GetWindow(c, GW_HWNDNEXT);
            }
        }
        match self.page.get() {
            Page::Key => self.set(id::TITLE, "준비됐어요"),
            Page::Welcome => self.set(id::TITLE, "어디에서 찾을까요?"),
            _ => (),
        }
        unsafe {
            InvalidateRect(self.h, null(), 0);
        }
    }
    fn fit_column(&self, id: i32) {
        let h = self.ctl(id);
        let mut r = RECT::default();
        unsafe {
            GetClientRect(h, &mut r);
            if SendMessageW(h, LVM_GETCOLUMNWIDTH, 0, 0) != r.right as isize {
                SendMessageW(h, LVM_SETCOLUMNWIDTH, 0, r.right as _);
            }
        }
    }

    /// 0 아직 모름, 1 아무것도 안 침, 2 결과 없음.
    fn empty_kind(&self) -> i32 {
        if self.turn.get() != self.shown.get() && self.shown.get() == 0 {
            0
        } else if self.ask.borrow().blank() {
            1
        } else if self.found.borrow().whole {
            2
        } else {
            0
        }
    }
    fn empty_area(&self) -> Area {
        let (w, h) = self.room();
        let y = self.top() + 104.;
        let all = h - y - FOOT;
        let ih = (all - 96.).min(300.);
        area(40., y + (all - ih - 40.) / 2., w - 80., ih)
    }
    /// 왜 없는지. 다 못 봤으면 없다고 하지 않는다.
    fn empty_words(&self) -> (String, String) {
        let s = self.status.borrow();
        let a = self.ask.borrow();
        if let Some(h) = &a.hint {
            return ("이렇게 적어 주세요".into(), h.clone());
        }
        if s.loading || s.walking {
            return (
                "아직 다 못 봤어요".into(),
                format!(
                    "폴더를 읽는 중이에요. 지금까지 파일 {}개를 봤어요.",
                    say::many(s.files)
                ),
            );
        }
        let roots = self.shared().roots();
        let names = roots
            .iter()
            .map(|r| {
                let s = self.places.say(&r.path);
                format!("‘{}’", s.rsplit(" › ").next().unwrap_or(&s))
            })
            .collect::<Vec<_>>();
        let where_ = match names.len() {
            0 => "고른 폴더".into(),
            1 => names[0].clone(),
            2 => format!("{} {}", say::with(&names[0], "과", "와"), names[1]),
            n => format!("{}, {} 등 {n}곳", names[0], names[1]),
        };
        if a.only == Only::Unread {
            return (
                "못 읽은 문서가 없어요".into(),
                "글자를 읽기로 한 문서는 모두 봤어요.".into(),
            );
        }
        if s.done < s.docs {
            return (
                "이름에는 없어요".into(),
                format!(
                    "{where_}에서 찾았어요. 문서 속 글자는 {}개 중 {}개까지 봤어요.",
                    say::many(s.docs),
                    say::many(s.done)
                ),
            );
        }
        let n = s.unread.values().sum::<usize>();
        let more = if !s.offline.is_empty() {
            "연결되지 않은 폴더가 있어서 지난 목록에서만 찾았어요.".into()
        } else if n > 0 {
            format!("내용을 못 읽은 문서 {}개는 이름만 봤어요.", say::many(n))
        } else if a.only != Only::All {
            "위에서 ‘전체’를 누르면 모든 종류에서 찾아요.".into()
        } else {
            "글자를 줄이거나 다른 말로 찾아 보세요.".into()
        };
        (format!("{where_}에는 없어요"), more)
    }

    pub fn paint(&self) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(self.h, &mut ps);
            let mut r = RECT::default();
            GetClientRect(self.h, &mut r);
            let m = CreateCompatibleDC(dc);
            let b = CreateCompatibleBitmap(dc, r.right.max(1), r.bottom.max(1));
            let old = SelectObject(m, b);
            let t = self.theme.get();
            if let Some(c) = Canvas::new(m, 0, 0, r.right, r.bottom, self.scale.get(), t.back) {
                self.draw(&c)
            }
            let p = ps.rcPaint;
            BitBlt(
                dc,
                p.left,
                p.top,
                p.right - p.left,
                p.bottom - p.top,
                m,
                p.left,
                p.top,
                SRCCOPY,
            );
            SelectObject(m, old);
            DeleteObject(b);
            DeleteDC(m);
            EndPaint(self.h, &ps);
        }
    }
    fn draw(&self, c: &Canvas) {
        let t = self.theme.get();
        let (w, h) = self.room();
        let y = self.top();
        match self.page.get() {
            Page::Find => {
                if y > 0. {
                    c.line(0., y - 0.5, w, y - 0.5, t.line, 1.)
                }
                c.fill(area(0., y, w, 60.), 0., t.field);
                c.lens(20., y + 21., t.accent);
                let list = self.list_area();
                c.line(0., list.y - 0.5, w, list.y - 0.5, t.line, 1.);
                let found = self.found.borrow();
                let ask = self.ask.borrow();
                if found.hits.is_empty() {
                    let a = self.empty_area();
                    match self.empty_kind() {
                        1 => {
                            let s = self.status.borrow();
                            let lead = if s.loading || s.walking && s.files == 0 {
                                "폴더를 읽는 중이에요. 잠시만요."
                            } else {
                                "두세 글자만 쳐 보세요. 초성도 돼요."
                            };
                            c.text(
                                lead,
                                area(a.x, a.y + a.h / 2. - 10., a.w, 30.),
                                &ink(16., t.soft).mode(CENTER),
                            );
                        }
                        2 => {
                            let (head, more) = self.empty_words();
                            paint::load_cat();
                            let pic = (a.h - 92.).clamp(60., 170.);
                            c.picture(CAT, area(a.x, a.y, a.w, pic));
                            c.text(
                                &head,
                                area(a.x, a.y + pic + 12., a.w, 30.),
                                &ink(19., t.text).bold().mode(CENTER),
                            );
                            c.text(
                                &more,
                                area(a.x, a.y + pic + 44., a.w, 24.),
                                &ink(15., t.soft).mode(CENTER),
                            );
                        }
                        _ => (),
                    }
                } else {
                    let n = self.picked();
                    let reads = n.is_some_and(|n| {
                        crate::engine::reads(
                            &self.shared().roots(),
                            &found.row(&found.hits[n]).0.path,
                        )
                    });
                    let s = self.status.borrow();
                    let sa = self.side_area();
                    side(
                        c,
                        sa,
                        &Side {
                            found: &found,
                            n,
                            ask: &ask,
                            places: &self.places,
                            theme: &t,
                            peek: &self.peek.borrow(),
                            reads,
                            done: !s.walking && s.done >= s.docs,
                        },
                    );
                    if self.narrow() {
                        c.line(0., sa.y, w, sa.y, t.line, 1.)
                    } else {
                        c.line(sa.x, sa.y, sa.x, sa.y + sa.h, t.line, 1.)
                    }
                }
                self.draw_foot(c, w, h)
            }
            Page::Welcome => {
                paint::load_cat();
                let cat = (h - 404.).clamp(56., 210.);
                c.picture(CAT, area(0., ((h - cat - 372.) / 2.).max(8.), w, cat));
                self.draw_note(c, w, h)
            }
            Page::Key => self.draw_note(c, w, h),
            Page::Neat => {
                self.draw_neat(c, w, y, h);
                self.draw_note(c, w, h)
            }
            Page::Settings => {
                c.line(0., y - 0.5, w, y - 0.5, t.line, 1.);
                self.draw_note(c, w, h)
            }
        }
    }
    fn draw_note(&self, c: &Canvas, w: f32, h: f32) {
        if let Some((s, _)) = &*self.note.borrow() {
            let t = self.theme.get();
            c.fill(area(0., h - FOOT, w, FOOT), 0., t.panel);
            c.text(
                s,
                area(16., h - FOOT + 8., w - 32., 22.),
                &ink(15., t.text).mode(CENTER),
            );
        }
    }
    fn draw_foot(&self, c: &Canvas, w: f32, h: f32) {
        let t = self.theme.get();
        let y = h - FOOT;
        c.fill(area(0., y, w, FOOT), 0., t.panel);
        c.line(0., y + 0.5, w, y + 0.5, t.line, 1.);
        if let Some((s, _)) = &*self.note.borrow() {
            c.text(s, area(16., y + 8., w - 32., 22.), &ink(15., t.text));
            return;
        }
        let right = say::progress(&self.status.borrow(), self.shared().paused());
        let found = self.found.borrow();
        let right = if found.hits.is_empty() || self.ask.borrow().blank() {
            right
        } else {
            let n = say::many(found.hits.len());
            let s = self.status.borrow();
            if found.whole && !s.walking && s.done >= s.docs {
                format!("{n}개 찾음")
            } else if !found.whole {
                format!("{n}개 · 문서 속을 찾는 중")
            } else {
                format!("{n}개 · {right}")
            }
        };
        let rw = (width(&right, 14., false) + 2.).min(w * 0.5);
        c.text(
            &right,
            area(w - 16. - rw, y + 9., rw + 1., 20.),
            &ink(14., t.soft),
        );
        let mut x = 16.;
        let keys: &[_] = if found.hits.is_empty() {
            &[("Esc", "닫기"), ("Tab", "더 하기")]
        } else {
            &[
                ("Enter", "열기"),
                ("Ctrl+Enter", "폴더"),
                ("Ctrl+C", "복사"),
                ("Tab", "더 하기"),
            ]
        };
        for (key, what) in keys {
            let (a, b) = (width(key, 14., true), width(what, 14., false));
            if x + a + b + 30. > w - rw - 24. {
                break;
            }
            c.text(key, area(x, y + 9., a + 2., 20.), &ink(14., t.text).bold());
            c.text(
                what,
                area(x + a + 6., y + 9., b + 2., 20.),
                &ink(14., t.soft),
            );
            x += a + b + 24.
        }
    }

    pub fn notify(&self, l: isize) -> isize {
        unsafe {
            let n = &*(l as *const NMHDR);
            let id = n.idFrom as i32;
            match n.code {
                NM_CUSTOMDRAW if matches!(id, id::LIST | id::ROOTS | id::N_LIST) => {
                    let d = &*(l as *const NMLVCUSTOMDRAW);
                    match d.nmcd.dwDrawStage {
                        CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as _,
                        CDDS_POSTPAINT => {
                            // 줄이 없는 아래쪽에 Windows가 긋는 세로선을 덮는다.
                            let mut r = RECT::default();
                            GetClientRect(n.hwndFrom, &mut r);
                            let many = SendMessageW(n.hwndFrom, LVM_GETITEMCOUNT, 0, 0);
                            if many > 0 {
                                let mut last = RECT {
                                    left: LVIR_BOUNDS as _,
                                    ..Default::default()
                                };
                                SendMessageW(
                                    n.hwndFrom,
                                    LVM_GETITEMRECT,
                                    many as usize - 1,
                                    &mut last as *mut _ as isize,
                                );
                                r.top = last.bottom
                            }
                            if r.top < r.bottom {
                                FillRect(d.nmcd.hdc, &r, self.brushes.get()[0]);
                            }
                            0
                        }
                        CDDS_ITEMPREPAINT => {
                            self.draw_row(n.hwndFrom, id, d.nmcd.hdc, d.nmcd.dwItemSpec);
                            CDRF_SKIPDEFAULT as _
                        }
                        _ => 0,
                    }
                }
                NM_CUSTOMDRAW => {
                    // 버튼은 지우기 단계를 먼저 알린다. 거기서 건너뛰면 아무것도 그려지지 않는다.
                    let d = &*(l as *const NMCUSTOMDRAW);
                    if d.dwDrawStage != CDDS_PREPAINT {
                        return 0;
                    }
                    self.draw_button(n.hwndFrom, id, d);
                    CDRF_SKIPDEFAULT as _
                }
                LVN_GETDISPINFOW if id == id::LIST => {
                    let d = &mut *(l as *mut NMLVDISPINFOW);
                    if d.item.mask & LVIF_TEXT != 0 && d.item.cchTextMax > 0 {
                        let s = spoken(&self.found.borrow(), d.item.iItem as usize, &self.places);
                        let mut w = s.encode_utf16().collect::<Vec<_>>();
                        w.truncate(d.item.cchTextMax as usize - 1);
                        w.push(0);
                        std::ptr::copy_nonoverlapping(w.as_ptr(), d.item.pszText, w.len());
                    }
                    0
                }
                LVN_GETDISPINFOW if id == id::N_LIST => {
                    let d = &mut *(l as *mut NMLVDISPINFOW);
                    if d.item.mask & LVIF_TEXT != 0 && d.item.cchTextMax > 0 {
                        let s = self.neat_spoken(d.item.iItem as usize);
                        let mut w = s.encode_utf16().collect::<Vec<_>>();
                        w.truncate(d.item.cchTextMax as usize - 1);
                        w.push(0);
                        std::ptr::copy_nonoverlapping(w.as_ptr(), d.item.pszText, w.len());
                    }
                    0
                }
                LVN_ITEMCHANGED if id == id::N_LIST => {
                    let d = &*(l as *const NMLISTVIEW);
                    if (d.uNewState ^ d.uOldState) & LVIS_SELECTED != 0 {
                        // 고른 줄에 따라 아래 버튼이 달라진다.
                        PostMessageW(self.h, neat::NEAT, 0, 0);
                    }
                    0
                }
                NM_CLICK | NM_DBLCLK if id == id::N_LIST => {
                    let a = &*(l as *const NMITEMACTIVATE);
                    if a.iItem >= 0 {
                        if (a.ptAction.x as f32) < 48. * self.scale.get() {
                            self.neat_toggle(a.iItem as usize)
                        } else if n.code == NM_DBLCLK {
                            self.queue(act::N_REVEAL)
                        }
                    }
                    0
                }
                LVN_ITEMCHANGED if id == id::LIST => {
                    let d = &*(l as *const NMLISTVIEW);
                    if d.uNewState & LVIS_SELECTED != 0 && d.uOldState & LVIS_SELECTED == 0 {
                        self.look()
                    }
                    0
                }
                NM_DBLCLK if id == id::LIST => {
                    if (*(l as *const NMITEMACTIVATE)).iItem >= 0 {
                        self.queue(act::OPEN)
                    }
                    0
                }
                NM_RCLICK if id == id::LIST => {
                    if (*(l as *const NMITEMACTIVATE)).iItem >= 0 {
                        self.queue(act::MORE)
                    }
                    0
                }
                LVN_BEGINDRAG if id == id::LIST => {
                    self.queue(act::DRAG);
                    0
                }
                _ => 0,
            }
        }
    }
    unsafe fn draw_row(&self, list: HWND, id: i32, dc: HDC, n: usize) {
        unsafe {
            let mut r = RECT {
                left: LVIR_BOUNDS as _,
                ..Default::default()
            };
            SendMessageW(list, LVM_GETITEMRECT, n, &mut r as *mut _ as isize);
            let t = self.theme.get();
            let k = self.scale.get();
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let Some(c) = Canvas::new(dc, r.left, r.top, w, h, k, t.back) else {
                return;
            };
            let picked = SendMessageW(list, LVM_GETITEMSTATE, n, LVIS_SELECTED as _) as u32
                & LVIS_SELECTED
                != 0;
            let focused = GetFocus() == list;
            let w = w as f32 / k;
            if id == id::LIST {
                return row(
                    &c,
                    &Line {
                        found: &self.found.borrow(),
                        ask: &self.ask.borrow(),
                        places: &self.places,
                        theme: &t,
                        n,
                        picked,
                        focused,
                        w,
                    },
                );
            }
            if id == id::N_LIST {
                return self.neat_row(&c, n, w, picked, focused);
            }
            let roots = self.shared().roots();
            let Some(r) = roots.get(n) else { return };
            let (text, soft) = if picked && t.contrast {
                (t.on_pick, t.on_pick)
            } else {
                (t.text, t.soft)
            };
            if picked {
                c.fill(area(0., 2., w, ROW - 4.), 8., t.pick);
                if focused {
                    c.frame(area(0., 2., w, ROW - 4.), 8., 0, t.accent, 1.5)
                }
            }
            c.kind(
                Kind::Folder,
                12.,
                12.,
                &t,
                (picked && t.contrast).then_some(text),
            );
            let s = self.places.say(&r.path);
            c.text(&s, area(58., 7., w - 70., 24.), &ink(16., text));
            let off = self.status.borrow().offline.contains(&r.path);
            c.text(
                if off {
                    "연결되지 않았어요. 지난 목록에서 찾아요."
                } else if r.body {
                    "파일 이름과 문서 속 글자"
                } else {
                    "파일 이름만"
                },
                area(58., 31., w - 70., 20.),
                &ink(14., soft),
            );
        }
    }
    unsafe fn draw_button(&self, h: HWND, id: i32, d: &NMCUSTOMDRAW) {
        let t = self.theme.get();
        let k = self.scale.get();
        let (w, ht) = (d.rc.right - d.rc.left, d.rc.bottom - d.rc.top);
        let tab = matches!(
            id,
            id::TAB_FIND | id::TAB_NEAT | id::TAB_EXPERT | id::TAB_SETTINGS
        );
        let chip = id::CHIPS.contains(&id);
        let back = t.back;
        // 배경도 한 번에 그려 깜빡이지 않는다.
        let Some(c) = Canvas::new(d.hdc, d.rc.left, d.rc.top, w, ht, k, back) else {
            return;
        };
        let (w, ht) = (w as f32 / k, ht as f32 / k);
        let hot = d.uItemState & CDIS_HOT != 0;
        let down = d.uItemState & CDIS_SELECTED != 0;
        let focus = unsafe { GetFocus() } == h;
        let style = unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32 & 0xf;
        let on = if tab {
            matches!(
                (id, self.page.get()),
                (id::TAB_FIND, Page::Find)
                    | (id::TAB_NEAT, Page::Neat)
                    | (id::TAB_SETTINGS, Page::Settings)
            )
        } else {
            unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) == 1 }
        };
        let text = text_of(h);
        let all = area(1., 1., w - 2., ht - 2.);
        let middle = |x: f32, w: f32| area(x, 0., w, ht);
        if style == BS_AUTOCHECKBOX as u32 {
            let s = 20.;
            let b = area(4., (ht - s) / 2., s, s);
            if on {
                c.fill(b, 5., t.accent);
                let (x, y) = (b.x, b.y);
                c.shape(
                    &[(x + 4.5, y + 10.5), (x + 8.5, y + 14.5), (x + 15.5, y + 6.)],
                    0,
                    t.on_accent,
                    2.2,
                )
            } else {
                c.frame(b, 5., t.field, if hot { t.accent } else { t.soft }, 1.5)
            }
            c.text(&text, middle(32., w - 34.), &ink(15., t.text).mode(MIDDLE));
            if focus {
                c.frame(all, 7., 0, t.accent, 1.5)
            }
            return;
        }
        if let Some(n) = id::N_CARDS.iter().position(|c| *c == id) {
            let (head, low) = text.split_once('\n').unwrap_or((&text, ""));
            c.frame(
                all,
                12.,
                if hot || down { t.hover } else { t.field },
                if focus { t.accent } else { t.line },
                if focus { 2. } else { 1. },
            );
            let kind = [Kind::Document, Kind::Folder, Kind::Program, Kind::Video][n];
            let y = (ht - 52.) / 2.;
            c.kind(kind, 18., y + 9., &t, None);
            c.text(head, area(68., y, w - 80., 26.), &ink(17., t.text).bold());
            c.text(low, area(68., y + 28., w - 80., 22.), &ink(15., t.soft));
            return;
        }
        let off = d.uItemState & CDIS_DISABLED != 0;
        let strong = matches!(id, id::START | id::READY | id::N_GO | id::N_RESUME)
            || id == id::N_UNDO && self.page.get() == Page::Neat && self.undo_first();
        let (fill, line, paint) = if strong {
            (t.accent, 0, t.on_accent)
        } else if (chip || tab) && on {
            if t.contrast {
                (t.pick, 0, t.on_pick)
            } else {
                (t.pick, 0, t.text)
            }
        } else if chip || tab || id == id::SORT {
            (
                if hot || down { t.hover } else { 0 },
                if t.contrast { t.line } else { 0 },
                if chip || id == id::SORT {
                    t.soft
                } else {
                    t.text
                },
            )
        } else {
            (if hot || down { t.hover } else { t.field }, t.line, t.text)
        };
        let paint = if off { t.line } else { paint };
        c.frame(all, if chip { 16. } else { 8. }, fill, line, 1.);
        if focus {
            // 강조색 위에서도 보이도록 안쪽에 한 줄 더 긋는다.
            c.frame(all, if chip { 16. } else { 8. }, 0, t.accent, 2.);
            if strong {
                c.frame(area(4., 4., w - 8., ht - 8.), 6., 0, t.on_accent, 1.5)
            }
        }
        let mut i = ink(if strong { 17. } else { 15. }, paint).mode(MIDDLE);
        i.bold = strong || (chip || tab) && on;
        if id == id::SORT {
            let tw = width(&text, 15., false);
            let x = w - tw - 28.;
            c.text(&text, middle(x, tw + 2.), &i);
            let y = ht / 2. - 2.;
            c.shape(
                &[(w - 20., y), (w - 15.5, y + 4.5), (w - 11., y)],
                0,
                paint,
                1.6,
            )
        } else {
            c.text(&text, middle(4., w - 8.), &i.mode(CENTER));
        }
    }
}
