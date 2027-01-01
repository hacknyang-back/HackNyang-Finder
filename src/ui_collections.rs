use super::*;
use crate::collections::{Key, Scope};
pub(super) struct Selection {
    keys: Vec<Key>,
    top: usize,
}
pub(super) struct Back {
    mode: u16,
    selection: Selection,
}
pub(super) fn selection(h: HWND, p: &Page) -> Selection {
    let keys = selected(h)
        .into_iter()
        .filter_map(|n| p.line(n).and_then(|l| p.file(&l)).map(Key::from))
        .collect();
    Selection {
        keys,
        top: unsafe { SendMessageW(ctl(h, 5), LVM_GETTOPINDEX, 0, 0) } as usize,
    }
}
impl Selection {
    pub(super) fn apply(self, h: HWND, p: &Page) {
        unsafe {
            let list = ctl(h, 5);
            let state = LVITEMW {
                stateMask: LVIS_SELECTED,
                state: LVIS_SELECTED,
                ..Default::default()
            };
            let keys = self
                .keys
                .into_iter()
                .map(|k| (k.path.clone(), k))
                .collect::<std::collections::HashMap<_, _>>();
            for i in 0..p.len() {
                if let Some(l) = p.line(i)
                    && let Some(r) = p.file(&l)
                    && keys.get(&r.path).is_some_and(|k| *k == Key::from(r))
                {
                    SendMessageW(list, LVM_SETITEMSTATE, i, &state as *const _ as _);
                }
            }
            if self.top < p.len() {
                SendMessageW(list, LVM_ENSUREVISIBLE, self.top, 0);
            }
        }
    }
}
impl App {
    pub(super) fn remember(&mut self, p: &Page) {
        if matches!(self.v.mode, 10 | 68 | 78 | 79 | 83..=85) {
            self.back = Some(Back {
                mode: self.v.mode,
                selection: selection(self.h, p),
            })
        }
    }
    fn refill(&self) {
        let b = &self.v.book;
        unsafe {
            let combo = ctl(self.h, 65);
            SendMessageW(combo, CB_RESETCONTENT, 0, 0);
            for a in &b.albums {
                let label = format!(
                    "{} · {}",
                    if a.rule.is_some() { "자동" } else { "고정" },
                    a.name
                );
                SendMessageW(combo, CB_ADDSTRING, 0, wide(label).as_ptr() as _);
            }
            SendMessageW(combo, CB_SETCURSEL, b.active, 0);
        }
    }
    pub(super) fn open_list(&mut self, mode: u16) {
        self.v.mode = mode;
        self.v.col = -1;
        self.v.selected.clear();
        self.v.content.clear();
        self.v.text = get(self.h, 1).to_string_lossy().into_owned();
        self.refresh()
    }
    pub(super) fn collection(&mut self, id: u16, p: &Page) -> Result<(), String> {
        let h = self.h;
        if (111..=116).contains(&id) {
            return self.memory(id);
        }
        if id == 63 {
            let open = get(h, 63) != "찾기로";
            set(h, 63, if open { "찾기로" } else { "모아 보기" });
            layout(h, self.big, &mut self.fonts, false);
            if open {
                self.status("같은 파일을 여러 모음에 넣어도 복사되지 않아요. 이름을 입력하고 고정 또는 자동을 고르세요.")
            }
            return Ok(());
        }
        if id == 87 {
            unsafe {
                let menu = CreatePopupMenu();
                let ids = selected(h);
                let selected_files: Vec<_> = ids
                    .iter()
                    .filter_map(|&n| p.line(n).and_then(|l| p.file(&l)))
                    .collect();
                let some = |extensions: &[&str]| {
                    selected_files.is_empty()
                        || selected_files
                            .iter()
                            .any(|r| extensions.contains(&r.ext.as_str()))
                };
                for (cmd, label) in [
                    (132, "작업 서랍에 담기  Ctrl+D"),
                    (175, "즐겨찾기 추가  Ctrl+I"),
                    (176, "즐겨찾기에서 빼기"),
                    (177, "즐겨찾기 보기  Ctrl+Shift+I"),
                    (131, "작업 서랍 열기  Ctrl+Shift+D"),
                    (119, "서랍 도구와 달력"),
                    (96, "현재 목록의 교재 본문으로 관련본 찾기"),
                    (97, "선택한 교재 연결 점검"),
                    (122, "교재와 확인한 파일을 현재 모음에 넣기"),
                    (98, "다운로드 확장자와 머리글 확인"),
                    (120, "같은 뜻의 이름 찾기"),
                    (127, "태그 붙이기 · 모음 이름 칸에 입력"),
                    (128, "입력한 태그만 떼기"),
                    (129, "태그와 분류로 찾는 법"),
                    (121, "동의어 편집 · 모음 이름 칸에 도커=Docker"),
                    (123, "공유 사본과 OCR 지원 상태"),
                    (124, "공유용 JPEG 사본 만들기"),
                    (125, "선택한 쪽 OCR 사본 만들기"),
                    (95, "현재 목록의 사진 날짜·유사 후보 분석"),
                    (
                        126,
                        if grid::active() {
                            "목록 보기"
                        } else {
                            "사진 격자 보기"
                        },
                    ),
                    (99, "두 사진 축소본 나란히 비교"),
                    (100, "최근 분석 결과"),
                    (48, "선택한 폴더 전체에서 문장 찾기"),
                    (50, "관련 버전"),
                    (49, "문서 비교"),
                    (53, "음악 비교"),
                    (60, "그림 비교"),
                    (61, "영상 비교"),
                    (62, "나란히 보기"),
                    (20, "원본 경로 복사"),
                    (111, "내 PC에서 모음과 선택만 기억"),
                    (112, "현재 위치의 이름 목록까지 기억"),
                    (113, "내 PC에서 기록 불러오기"),
                    (114, "마지막 확인 목록 · 읽기 전용"),
                    (115, "이 창의 기억 해제"),
                    (116, "저장 기록 지우기"),
                    (63, "찾기와 모아 보기 전환"),
                ] {
                    let show = match cmd {
                        124 | 125 => {
                            crate::converter::enabled()
                                && selected_files.len() == 1
                                && selected_files[0].role == Role::Target
                        }
                        97 => selected_files.len() == 1 && some(&["md", "html", "htm"]),
                        122 => self
                            .j
                            .recent
                            .as_ref()
                            .is_some_and(|p| p.items.first().is_some_and(|l| l.kind == "교재")),
                        20 => !selected_files.is_empty(),
                        121 | 127 | 128 => IsWindowVisible(ctl(h, 64)) != 0,
                        62 => p.gallery.is_some(),
                        95 => some(&["jpg", "png", "jpeg", "heic", "webp"]),
                        96 => some(&["pdf", "docx", "hwpx", "hwp", "txt", "md", "html"]),
                        49 | 53 | 60 | 61 | 99 => {
                            let n = if ids.is_empty() { p.len() } else { ids.len() };
                            n == 2
                                && match cmd {
                                    53 => some(&["mp3"]),
                                    61 => some(&["mp4"]),
                                    60 | 99 => some(&["jpg", "jpeg", "png"]),
                                    _ => some(&[
                                        "txt", "md", "htm", "html", "hwpx", "hwp", "docx", "pdf",
                                    ]),
                                }
                        }
                        _ => true,
                    };
                    if show {
                        AppendMenuW(menu, MF_STRING, cmd, wide(label).as_ptr());
                    }
                }
                let mut r = RECT::default();
                GetWindowRect(
                    ctl(
                        h,
                        if IsWindowVisible(ctl(h, 87)) != 0 {
                            87
                        } else {
                            118
                        },
                    ),
                    &mut r,
                );
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
                    r.right,
                    r.top,
                    0,
                    h,
                    null(),
                );
                DestroyMenu(menu);
                if cmd != 0 {
                    self.command(cmd as u16, 0)
                }
            }
            return Ok(());
        }
        if id == 89 {
            let mode = if let Some(back) = self.back.take() {
                self.restore = Some(back.selection);
                back.mode
            } else {
                10
            };
            self.open_list(mode);
            return Ok(());
        }
        if !self.j.done {
            return Err("폴더 검사가 끝난 뒤 다시 선택하세요.".into());
        }
        let scope = Scope::new(&self.v.roots, &self.j.report);
        let name = get(h, 64).to_string_lossy().into_owned();
        let rule = get(h, 1).to_string_lossy().into_owned();
        let mut next = self.v.mode;
        match id {
            68 => {
                let i = unsafe { SendMessageW(ctl(h, 65), CB_GETCURSEL, 0, 0) } as usize;
                if i >= self.v.book.albums.len() {
                    return Err(
                        "모음 이름을 입력하고 새 고정 모음이나 새 자동 모음을 누르세요.".into(),
                    );
                }
                self.v.book.active = i;
                next = 68;
            }
            78 | 79 | 83..=85 => next = id,
            66 | 67 | 73 | 74 => {
                self.history.apply(&mut self.v.book, |b| {
                    b.named(&name, (id == 67).then_some(rule), &scope, id)
                })?;
                set(h, 64, "");
                if id == 67 {
                    set(h, 1, "");
                    next = 68
                } else if id == 66 {
                    self.refill();
                    self.status("고정 모음을 만들었어요. 파일을 고르고 ‘모음에 넣기’를 누르세요.");
                    return Ok(());
                }
            }
            129 => {
                unsafe {
                    MessageBoxW(h,wide("모음 이름 칸에 여행을 입력하고 파일을 고른 뒤 도구 더보기에서 태그를 붙이세요.\r\n\r\n검색과 자동 모음에서 태그:여행 또는 -태그:여행을 쓰세요.\r\n사진 분석 뒤 촬영일:2025-03, 기기:Galaxy, 관련본 분석 뒤 본문:8080, 제목:도커를 쓸 수 있어요. 제목은 첫 문단 후보예요.\r\n분류:미검토, 분류:검토끝, 분류:보호, 분류:사진, 분류:캡처, 분류:교재도 쓸 수 있어요. 분류:미분류는 태그 없는 파일입니다.\r\n공백은 모두 일치, 자동 모음에서 | 양쪽에 공백을 두면 하나라도 일치예요.").as_ptr(),w!("태그와 분류"),MB_OK);
                }
                return Ok(());
            }
            177 => {
                self.fold_drawer();
                set(h, 1, "태그:즐겨찾기");
                self.open_list(10);
                return Ok(());
            }
            69..=72 | 80 | 81 | 86 | 127 | 128 | 175 | 176 => {
                if self.busy || !Arc::ptr_eq(&p.rows, &self.j.rows) {
                    return Err("목록이 바뀌었어요. 다시 선택하세요.".into());
                }
                let s = selection(h, p);
                if selected(h).into_iter().any(|n| {
                    p.line(n)
                        .and_then(|l| p.file(&l))
                        .is_none_or(Entry::sensitive)
                }) {
                    return Err("민감한 경로는 모음에서 제외합니다.".into());
                }
                self.history.apply(&mut self.v.book, |b| {
                    if matches!(id, 175 | 176) {
                        b.tag(s.keys.clone(), "즐겨찾기", id == 175)
                    } else if id >= 127 {
                        b.tag(s.keys.clone(), &name, id == 127)
                    } else {
                        b.mark(&scope, s.keys.clone(), id)
                    }
                })?;
                if matches!(id, 175 | 176) {
                    self.status(if id == 175 {
                        "즐겨찾기에 추가했어요. Ctrl+Shift+I로 확인하세요."
                    } else {
                        "즐겨찾기에서 뺐어요. 원본은 유지돼요."
                    });
                    if self.v.text.contains("즐겨찾기") && self.v.mode == 10 {
                        self.refresh()
                    }
                    return Ok(());
                }
                if id >= 127 && !matches!(next, 68 | 78 | 79 | 83..=85) {
                    next = 83;
                }
                self.restore = Some(s);
                if id <= 72 {
                    next = 68
                } else if id == 86 {
                    self.j.cancel_analysis();
                    next = 78
                }
            }
            75 => {
                let a = self.v.book.current()?;
                let msg = format!("‘{}’ 모음만 지워요. 원본은 모두 그대로예요.", a.name);
                if unsafe {
                    MessageBoxW(
                        h,
                        wide(msg).as_ptr(),
                        w!("모음만 삭제"),
                        MB_OKCANCEL | MB_DEFBUTTON2,
                    )
                } != IDOK
                {
                    return Ok(());
                }
                self.history.apply(&mut self.v.book, |b| {
                    b.albums.remove(b.active);
                    b.active = b.active.saturating_sub(1);
                    Ok(())
                })?;
                next = 10;
            }
            76 | 77 => {
                if !self.history.step(&mut self.v.book, id == 77) {
                    return Err("더 바꿀 분류가 없어요. 최근 20번까지 기억합니다.".into());
                }
                if self.v.book.albums.is_empty() {
                    next = 10
                }
            }
            82 => {
                if !rule.is_empty() {
                    return Err("검색칸을 비우고 폴더 전체를 확인한 뒤 기준을 남겨 주세요.".into());
                }
                self.history.apply(&mut self.v.book, |b| {
                    b.checkpoint(scope, &self.j.rows, &self.j.report)
                })?;
                next = 79;
            }
            88 => {
                let q = crate::collections::parse(Some(&rule))?;
                let a = self.v.book.current()?;
                let old = crate::collections::parse(a.rule.as_deref())?;
                let (mut add, mut remove) = (0, 0);
                for r in self.j.rows.iter().filter(|r| !r.sensitive()) {
                    if a.picks.contains_key(&Key::from(r.as_ref())) {
                        continue;
                    }
                    match (
                        old.iter().any(|x| x.with_view(r, &self.v)),
                        q.iter().any(|x| x.with_view(r, &self.v)),
                    ) {
                        (true, false) => remove += 1,
                        (false, true) => add += 1,
                        _ => (),
                    }
                }
                let msg = format!(
                    "{} · 추가 {add}개 · 이탈 {remove}개\r\n검사 제외 또는 실패 {}건 · 직접 선택은 유지해요.",
                    a.name,
                    self.j.report.issues.values().sum::<usize>()
                );
                if unsafe {
                    MessageBoxW(
                        h,
                        wide(msg).as_ptr(),
                        w!("조건 미리보기"),
                        MB_OKCANCEL | MB_DEFBUTTON2,
                    )
                } != IDOK
                {
                    return Ok(());
                }
                self.history.apply(&mut self.v.book, |b| {
                    b.edit(&scope)?.rule = Some(rule);
                    Ok(())
                })?;
                set(h, 1, "");
                next = 68
            }
            _ => return Ok(()),
        }
        self.refill();
        self.open_list(next);
        Ok(())
    }
}

impl App {
    fn memory(&mut self, id: u16) -> Result<(), String> {
        use crate::memory::*;
        let h = self.h;
        if id == 114 {
            let list = self
                .previous
                .as_ref()
                .ok_or("이름 목록을 기억한 기록이 없어요.")?;
            if list.scope.roots != self.v.roots {
                return Err("선택 범위가 바뀌어 이전 목록을 숨겼어요.".into());
            }
            let q = crate::query::fold(&get(h, 1).to_string_lossy());
            let mut page = Page::default();
            for path in list.files.keys() {
                if crate::query::fold(&show(path)).contains(&q) {
                    page.items.push(Line {
                        title: show(path),
                        kind: "이전 목록".into(),
                        detail: "현재 연결·존재 미확인 · 열기와 비교 잠김".into(),
                        ..Default::default()
                    })
                }
            }
            self.v.photos = Default::default();
            self.v.texts = Default::default();
            self.j.stop();
            self.j.rows = Arc::default();
            self.j.report = Default::default();
            self.back = None;
            self.restore = None;
            self.v.selected.clear();
            self.due = None;
            self.busy = false;
            self.status(&format!(
                "마지막 확인 {} · 이전 목록 {}개 · 현재 존재 미확인 · 다시 검사로 복귀",
                date((list.time as i64 + 11644473600) * 10000000),
                page.len()
            ));
            self.display(Arc::new(page));
            return Ok(());
        }
        if id == 115 {
            self.v.photos = Default::default();
            self.v.texts = Default::default();
            self.j.stop();
            self.display(Arc::default());
            self.due = None;
            self.busy = false;
            self.j.rows = Arc::default();
            self.j.report = Default::default();
            self.back = None;
            self.restore = None;
            self.previous = None;
            self.record = None;
            self.drawer = Default::default();
            set(h, 119, "작업 서랍 ▾");
            self.pinned = Report::default();
            self.v.book = Default::default();
            self.history = Default::default();
            self.refill();
            self.saved_roots.clear();
            self.saved.clear();
            self.v = View {
                mode: 10,
                col: -1,
                ..Default::default()
            };
            set(h, 8, "");
            set(h, 1, "");
            set(h, 2, "");
            set(h, 64, "");
            set(h, 168, "");
            unsafe {
                SendMessageW(ctl(h, 164), CB_RESETCONTENT, 0, 0);
            }
            self.status("이 창의 선택과 위치 기억을 해제했어요. 저장 기록은 그대로예요.");
            return Ok(());
        }
        let dir = location()?;
        if self
            .v
            .roots
            .iter()
            .any(|(p, _)| dir.starts_with(p) || p.starts_with(&dir))
        {
            return Err("기록 위치와 검사 범위가 겹쳐요. 범위를 좁히고 다시 검사하세요.".into());
        }
        let ask = |msg: &str| unsafe {
            MessageBoxW(
                h,
                wide(msg).as_ptr(),
                w!("내 PC에서 기억하기"),
                MB_OKCANCEL | MB_DEFBUTTON2,
            ) == IDOK
        };
        if id == 113 {
            if !self.v.roots.is_empty() || !self.v.book.albums.is_empty() {
                return Err("새 창에서 불러오세요. 이번 창의 선택을 유지했어요.".into());
            }
            let (r, m) = load(&dir)?;
            if !ask(
                "저장했던 서랍·판본·작업 이력·모음과 위치를 불러올까요? 이전 목록은 읽기 전용입니다. 다시 검사를 눌러 현재 연결을 확인하세요.",
            ) {
                return Ok(());
            }
            self.pinned.ids = r.scope.ids;
            self.v.roots = r.scope.roots;
            self.v.book = r.book;
            self.drawer.data = r.desk;
            self.drawer.compare_loaded = self.drawer.data.last().is_some();
            self.drawer_label();
            self.previous = r.list;
            self.record = Some(m);
            self.refill();
            self.history = Default::default();
            set(
                h,
                8,
                &self
                    .v
                    .roots
                    .iter()
                    .map(|(p, r)| format!("{} · {}", r.label(), show(p)))
                    .collect::<Vec<_>>()
                    .join("\r\n"),
            );
            self.status(
                "불러왔어요. 다시 검사 또는 도구 더보기에서 마지막 확인 목록을 선택하세요.",
            );
        } else if id == 116 {
            if self.record.is_none() {
                return Err("이 창에서 저장하거나 불러온 기록만 지울 수 있어요.".into());
            }
            if ask(
                "저장한 서랍·이력·모음과 이전 이름 목록을 지울까요? 원본과 사본은 유지해요. 이번 창의 분류는 남습니다. 디스크 완전 소거는 보장하지 않아요.",
            ) {
                self.record = save(&dir, None, self.record)?;
                self.previous = None;
                self.status("저장한 기록을 지웠어요. 자동 저장은 하지 않습니다.")
            }
        } else {
            if !self.j.done || !crate::collections::complete(&self.j.report) {
                return Err("폴더 검사를 끝낸 뒤 다시 시도하세요.".into());
            }
            let what = if id == 112 {
                "선택한 폴더의 파일 이름 목록과 검토 기준까지"
            } else {
                "모음과 직접 선택만 · 기존 이름 목록은 잊어요"
            };
            if !ask(&format!(
                "{what}\r\n서랍·달력·판본과 대상 경로·중단 기록도 삭제 전까지 보관해요.\r\n저장 위치 {}\r\n경로와 검색 조건도 민감할 수 있어요. 현재 Windows 사용자로 보호합니다. 자동 저장은 없어요. 도구 더보기에서 기억 해제 또는 저장 기록 지우기를 선택하세요.",
                show(&dir)
            )) {
                return Ok(());
            }
            let mut r = Record::snapshot(
                Scope::new(&self.v.roots, &self.j.report),
                &self.v.book,
                &self.j.rows,
                id == 112,
            )?;
            r.desk = self.drawer.data.clone();
            self.record = save(&dir, Some(&r), self.record)?;
            self.previous = r.list;
            self.status("이 시점의 선택을 기억했어요. 다음 변경도 직접 저장하세요.")
        }
        Ok(())
    }
}
