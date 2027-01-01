//! 검색·모음·비교의 현재 파일을 같은 서랍에 담는다.
use super::*;
use crate::{
    collections::{Key, Scope},
    drawer::*,
    memory,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::{atomic::AtomicUsize, mpsc},
    thread,
};
enum Reply {
    Audit(String),
    List(u64, Arc<Page>, bool),
    Add(u64, Result<(Work, usize, usize)>),
    Preview(u64, Result<Box<Review>>),
    Export(Box<Desk>, Option<Meta>, String),
}
#[derive(Default)]
pub(super) struct Panel {
    pub data: Desk,
    past: VecDeque<Work>,
    future: Vec<Work>,
    pub open: bool,
    previous_album: bool,
    reconnect: Option<(u128, Key)>,
    auditing: bool,
    pub compare_loaded: bool,
    pub feedback: Option<Instant>,
    pub review: Option<Review>,
    editing: Option<Arc<Page>>,
    task: Option<mpsc::Receiver<Reply>>,
    ctrl: Control,
    progress: Arc<AtomicUsize>,
    total: usize,
}
impl Panel {
    pub fn running(&self) -> bool {
        self.task.is_some()
    }
    pub fn cancel(&self) {
        self.ctrl.cancel()
    }
    fn job(&mut self, scan: &Control) -> (mpsc::Sender<Reply>, Control) {
        let (tx, rx) = mpsc::channel();
        self.task = Some(rx);
        self.auditing = false;
        self.ctrl = Control {
            quiet: scan.quiet.clone(),
            pause: scan.pause.clone(),
            ..Default::default()
        };
        self.progress = Default::default();
        (tx, self.ctrl.clone())
    }
    fn edit(&mut self, scope: &Scope, change: impl FnOnce(&mut Work) -> Result<()>) -> Result<()> {
        let mut w = self.data.work.clone();
        change(&mut w)?;
        let old = std::mem::replace(&mut self.data.work, w);
        self.data.scope = Some(scope.clone());
        if let Err(e) = self.data.check(scope) {
            self.data.work = old;
            return Err(e.into());
        }
        self.past.push_back(old);
        if self.past.len() > 20 {
            self.past.pop_front();
        }
        self.future.clear();
        self.review = None;
        self.editing = None;
        Ok(())
    }
}
fn ask(h: HWND, msg: &str) -> bool {
    unsafe {
        MessageBoxW(
            h,
            wide(msg).as_ptr(),
            w!("작업 서랍 · 확인"),
            MB_OKCANCEL | MB_DEFBUTTON2,
        ) == IDOK
    }
}
fn menu(h: HWND, count: usize, all: usize, outside: usize, desk: &Desk, connecting: bool) -> u16 {
    unsafe {
        let root = CreatePopupMenu();
        let item = |m, id, s: &str| AppendMenuW(m, MF_STRING, id, wide(s).as_ptr());
        item(
            root,
            131,
            &format!("서랍 펼치기 · 필터 밖 {outside}개\tCtrl+Shift+D"),
        );
        item(root, 132, &format!("선택 {count}개 담기\tCtrl+D"));
        item(root, 133, &format!("현재 결과 전체 담기 · {all}행"));
        if connecting {
            item(root, 171, "선택 파일로 다시 연결…");
            item(root, 178, "다시 연결 취소");
        }
        item(root, 169, "이 서랍 즐겨찾기 전환");
        let favorites = CreatePopupMenu();
        let mut stars = 0;
        for (n, d) in desk
            .work
            .drawers
            .iter()
            .enumerate()
            .filter(|(_, d)| d.favorite)
        {
            item(
                favorites,
                200 + n,
                &format!("★ {} · {}개", d.name.replace('&', "&&"), d.items.len()),
            );
            stars += 1;
        }
        if stars > 0 {
            AppendMenuW(root, MF_POPUP, favorites as usize, w!("즐겨찾는 서랍 열기"));
        } else {
            DestroyMenu(favorites);
        }
        let group = |name: &str, actions: &[(usize, &str)]| {
            let m = CreatePopupMenu();
            for &(id, s) in actions {
                item(m, id, s);
            }
            AppendMenuW(root, MF_POPUP, m as usize, wide(name).as_ptr())
        };
        group(
            "구성과 순서",
            &[
                (137, "선택을 위로"),
                (138, "선택을 아래로"),
                (139, "서랍에서 빼기"),
                (140, "이번 판 제외 전환"),
                (141, "강사용 표시 전환"),
                (142, "선택을 현재 파일로 다시 확인"),
                (170, "누락 또는 교체된 파일 다시 연결…"),
                (165, "선택을 다른 서랍에 담기"),
                (136, "새 이름으로 서랍 복제"),
                (143, "서랍 비우기"),
                (144, "되돌리기"),
                (145, "다시 실행"),
            ],
        );
        group(
            "사진 달력과 행사",
            &[
                (156, "사진 달력 보기"),
                (157, "선택한 사진 날짜 보정 · 이름 칸에 20270101"),
                (158, "행사 합치기·나누기 · 이름 칸에 행사명"),
                (159, "선택한 사진 보정 해제"),
            ],
        );
        item(root, 155, "지난 판과 비교 · 연결 제안 받기");
        item(root, 172, "번호로 이전 판과 비교 · 이름 칸에 판 번호");
        item(root, 174, "학생용 최종 검수 목록");
        item(root, 148, "확인한 참조 제안 담기");
        item(root, 160, "최근 준비 결과 열기");
        group(
            "판본과 내보내기",
            &[
                (146, "학생용으로 준비"),
                (147, "일반 사본 준비"),
                (149, "이 창에서만 내보내기"),
                (161, "재개 기록을 저장하고 내보내기"),
                (150, "실패·중단된 판 재시도 · 검증 후 이어가기"),
                (173, "내보낸 폴더 다시 검수 · 이름 칸에 판 번호 또는 공란"),
                (154, "중단 계획 해제"),
                (151, "작업 이력"),
                (152, "지난 판 다시 만들기"),
                (153, "지난 판을 새 서랍으로 복제"),
                (166, "이 창의 확정 판본 이력 지우기"),
            ],
        );
        group(
            "내 PC에서 기억",
            &[
                (111, "서랍·모음·이력 저장"),
                (112, "이름 목록까지 저장"),
                (113, "저장한 기록 불러오기"),
                (115, "이 창의 기억 해제"),
                (116, "저장 기록 지우기"),
            ],
        );
        item(root, 162, "서랍 접고 검색으로");
        let mut r = RECT::default();
        GetWindowRect(ctl(h, 119), &mut r);
        let cmd = TrackPopupMenu(root, TPM_RETURNCMD, r.left, r.bottom, 0, h, null());
        DestroyMenu(root);
        cmd as _
    }
}
impl App {
    pub(super) fn drawer_label(&self) {
        let work = &self.drawer.data.work;
        let n = work.current().map_or(0, |d| d.items.len());
        let label = if self.drawer.reconnect.is_some() {
            "다시 연결 ▾".into()
        } else {
            format!("작업 서랍 {n} ▾")
        };
        set(
            self.h,
            119,
            if self.drawer.open {
                "서랍 도구 ▾"
            } else {
                &label
            },
        );
        if self.drawer.open {
            unsafe {
                let combo = ctl(self.h, 164);
                SendMessageW(combo, CB_RESETCONTENT, 0, 0);
                for d in &work.drawers {
                    SendMessageW(
                        combo,
                        CB_ADDSTRING,
                        0,
                        wide(if d.favorite {
                            format!("★ {}", d.name)
                        } else {
                            d.name.clone()
                        })
                        .as_ptr() as _,
                    );
                }
                SendMessageW(combo, CB_SETCURSEL, work.active, 0);
            }
        }
    }
    pub(super) fn fold_drawer(&mut self) {
        if self.drawer.open {
            self.drawer.open = false;
            self.drawer.editing = None;
            set(self.h, 63, "모아 보기");
            self.drawer_label();
            layout(self.h, self.big, &mut self.fonts, false);
            self.v.mode = 10;
            self.v.selected.clear();
            self.v.col = -1;
        }
    }
    fn panel(&mut self, p: Arc<Page>, editing: bool) {
        if !self.drawer.open {
            self.drawer.previous_album = self.v.mode == 68 && get(self.h, 63) == "찾기로";
            self.drawer.open = true;
            set(self.h, 63, "모아 보기");
            self.drawer_label();
            layout(self.h, self.big, &mut self.fonts, false);
        } else {
            self.drawer_label()
        }
        self.busy = false;
        self.due = None;
        self.restore = None;
        self.j.filter.cancel();
        self.j.view_id += 1;
        self.v.mode = 131;
        self.drawer.editing = editing.then(|| p.clone());
        set(self.h, 6, "검색냥   /   작업 서랍");
        self.status(&p.summary);
        self.display(p)
    }
    fn list_drawer(&mut self) {
        self.drawer_page(true)
    }
    fn history_page(&mut self) {
        self.drawer_page(false)
    }
    fn drawer_page(&mut self, editing: bool) {
        let desk = &self.drawer.data;
        let rows = self.j.rows.clone();
        let build = move |desk: &Desk| {
            if editing {
                Self::list_page(desk, rows)
            } else {
                Self::history(desk)
            }
        };
        if self.j.rows.len() <= 4096
            && desk
                .work
                .current()
                .ok()
                .is_none_or(|d| d.items.len() <= 4096)
            && desk.editions.iter().map(|e| e.parts.len()).sum::<usize>() <= 4096
        {
            self.panel(build(desk), editing);
            return;
        }
        let data = desk.clone();
        let generation = self.j.view_id;
        let (tx, c) = self.drawer.job(&self.j.scan);
        self.drawer.total = 0;
        self.status("서랍 목록 준비 중 · 검색을 계속할 수 있어요.");
        thread::spawn(move || {
            background();
            let p = if c.stop.load(Ordering::Relaxed) {
                Arc::default()
            } else {
                build(&data)
            };
            let _ = tx.send(Reply::List(generation, p, editing));
        });
    }
    fn list_page(desk: &Desk, rows: Arc<Rows>) -> Arc<Page> {
        let mut page = Page {
            rows,
            ..Default::default()
        };
        let pending = desk.pending.as_ref();
        page.note="Ctrl+D로 검색 결과를 담으세요. 이름 칸은 서랍 이름·날짜·행사 입력에 써요.\r\n폴더 선택 → 학생용 또는 일반 준비 → 목록 확인 → 내보내기\r\n기본은 이 창에서만 기억해요.".into();
        if let Ok(d) = desk.work.current() {
            let rows = page
                .rows
                .iter()
                .enumerate()
                .map(|(n, r)| (r.path.as_os_str(), n))
                .collect::<HashMap<_, _>>();
            let mut missing = 0;
            let mut skip = 0;
            for (i, p) in d.items.iter().enumerate() {
                let index = rows.get(p.key.path.as_os_str()).copied();
                let mut kind = if p.omit {
                    skip += 1;
                    "이번 판 제외"
                } else if p.teacher {
                    "강사용"
                } else {
                    "직접 담음"
                };
                if index.is_none_or(|n| Key::from(page.rows[n].as_ref()) != p.key) {
                    kind = "원본 재확인";
                    missing += 1
                }
                page.items.push(Line {
                    group: i + 1,
                    index,
                    kind: kind.into(),
                    title: p
                        .key
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    size: p.key.size,
                    detail: format!(
                        "{} · {} · {}\r\n{}",
                        p.origin,
                        if p.teacher {
                            "강사용"
                        } else {
                            "강사용 미표시"
                        },
                        if p.omit { "제외" } else { "포함" },
                        show(&p.key.path)
                    ),
                });
            }
            page.note = format!(
                "{}{} · {}개\r\n{}\r\n서랍 도구 → 구성과 순서에서 누락을 다시 연결할 수 있어요.",
                if d.favorite { "★ " } else { "" },
                d.name,
                d.items.len(),
                page.note
            );
            page.summary = format!(
                "{}개 담음 · 제외 {skip}개 · 재확인 {missing}개 · {}",
                page.len(),
                d.name
            );
        } else {
            page.summary = "이름을 쓰고 새 서랍을 만들거나 검색에서 Ctrl+D로 담으세요.".into()
        }
        if let Some(p) = pending {
            page.note = format!(
                "중단 계획 · 서랍 도구에서 이어가기\r\n{}\r\n{}",
                show(&p.output(false)),
                page.note
            )
        }
        Arc::new(page)
    }
    fn history(desk: &Desk) -> Arc<Page> {
        let mut page = Page {
            summary: format!(
                "확정 {}판 · 마지막 확인 기록 · 현재 존재와 열람은 미확인",
                desk.editions.len()
            ),
            note: "원본과 사본은 이력과 따로 보관됩니다. 과거 내용은 복원하지 않아요.".into(),
            ..Default::default()
        };
        for text in desk.log.iter().rev() {
            page.items.push(Line {
                title: text.clone(),
                kind: "작업 이력".into(),
                detail: text.clone(),
                ..Default::default()
            })
        }
        for p in desk
            .pending
            .iter()
            .chain(desk.editions.iter().rev().map(Arc::as_ref))
        {
            let info = format!(
                "{}\r\n시작 {} · 대조 {} · 종료 {}\r\n재사용 {} B · 복사 {} B · 읽기 {} B\r\n{}",
                p.summary(),
                stamp(p.started),
                stamp(p.verified),
                stamp(p.finished),
                p.reused,
                p.copied,
                p.read,
                show(&p.output(p.finished != 0))
            );
            page.items.push(Line {
                title: p.summary(),
                kind: if p.finished == 0 {
                    "재개 대기"
                } else {
                    "마지막 대조"
                }
                .into(),
                detail: info.clone(),
                ..Default::default()
            });
            let previous = desk
                .editions
                .iter()
                .find(|a| a.uid == p.uid && a.number + 1 == p.number)
                .into_iter()
                .flat_map(|a| &a.parts)
                .map(|q| (&q.pick.key.path, q))
                .collect::<HashMap<_, _>>();
            let current = p
                .parts
                .iter()
                .map(|q| (&q.pick.key.path, q))
                .collect::<HashMap<_, _>>();
            for part in &p.parts {
                let before = previous.get(&part.pick.key.path).copied();
                let mut links = String::new();
                let old = before.map_or(&[][..], |b| b.links.as_slice());
                if let Some(base) = part.pick.key.path.parent() {
                    for rel in old.iter().filter(|r| !part.links.contains(r)) {
                        links += &format!("\r\n{} · 참조 제거", show(rel))
                    }
                    for rel in &part.links {
                        let path = base.join(rel);
                        let state = match current.get(&path) {
                            None => "미확인".into(),
                            Some(_) if !old.contains(rel) => "새 참조".into(),
                            Some(now) => crate::drawer::change(previous.get(&path).copied(), now),
                        };
                        links += &format!("\r\n{} · {state}", show(rel))
                    }
                }
                page.items.push(Line {
                    title: show(&part.rel),
                    size: part.pick.key.size,
                    kind: crate::drawer::change(before, part),
                    detail: format!(
                        "{}\r\n{} · 직접 참조 {}개 · 미확인 {}개{links}\r\n{}",
                        part.pick.origin,
                        show(&part.pick.key.path),
                        part.links.len(),
                        part.unknown,
                        info
                    ),
                    ..Default::default()
                });
            }
            let omitted = p
                .excluded
                .iter()
                .map(|x| &x.key.path)
                .collect::<HashSet<_>>();
            for (path, old) in previous {
                if !current.contains_key(path) && !omitted.contains(path) {
                    page.items.push(Line {
                        title: show(&old.rel),
                        kind: "지난 판에만 포함".into(),
                        detail: info.clone(),
                        ..Default::default()
                    })
                }
            }
            for x in &p.excluded {
                page.items.push(Line {
                    title: show(&x.key.path),
                    kind: "이번 판 제외".into(),
                    detail: info.clone(),
                    ..Default::default()
                })
            }
        }
        Arc::new(page)
    }
    pub(super) fn drawer_action(&mut self, id: u16, page: &Arc<Page>) -> Result<()> {
        let h = self.h;
        let input = get(h, 168).to_string_lossy().trim().to_owned();
        let selected = if matches!(id,119|132|137..=142|157..=159|165|170|171) {
            selected(h)
        } else {
            vec![]
        };
        if id == 119 {
            let outside = if self
                .drawer
                .data
                .work
                .current()
                .is_ok_and(|d| !d.items.is_empty())
            {
                let visible = (0..page.len())
                    .filter_map(|n| {
                        page.line(n)
                            .and_then(|l| page.file(&l))
                            .map(|r| r.path.as_os_str())
                    })
                    .collect::<HashSet<_>>();
                self.drawer.data.work.current().map_or(0, |d| {
                    d.items
                        .iter()
                        .filter(|p| !visible.contains(p.key.path.as_os_str()))
                        .count()
                })
            } else {
                0
            };
            let choice = menu(
                h,
                selected.len(),
                page.len(),
                outside,
                &self.drawer.data,
                self.drawer.reconnect.is_some(),
            );
            if choice != 0 {
                self.command(choice, 0)
            }
            return Ok(());
        }
        if id == 162 {
            let album =
                self.drawer.open && self.drawer.previous_album && self.v.book.current().is_ok();
            self.fold_drawer();
            if album {
                set(h, 63, "찾기로");
                layout(h, self.big, &mut self.fonts, false);
            }
            self.open_list(if album { 68 } else { 10 });
            return Ok(());
        }
        if !self.j.done || self.busy || self.due.is_some() {
            return Err("먼저 검사할 폴더를 추가하고 결과를 기다리세요.".into());
        }
        let scope = Scope::new(&self.v.roots, &self.j.report);
        self.drawer.data.check(&scope)?;
        if self.drawer.running() {
            return Err("서랍 작업 중이에요. 검색하거나 취소할 수 있어요.".into());
        }
        let desk = &self.drawer.data;
        let w = &desk.work;
        let from = if self.v.mode == 68 {
            format!(
                "모음 · {}",
                self.v
                    .book
                    .current()
                    .map(|a| a.name.as_str())
                    .unwrap_or("선택 자료")
            )
        } else if self.v.mode == 78 {
            "검토함".into()
        } else if grid::active() {
            "사진 격자".into()
        } else {
            "직접 선택".into()
        };
        if matches!(id, 132 | 133)
            && (if id == 133 {
                page.len()
            } else {
                selected.len()
            }) > 4096
        {
            if !Arc::ptr_eq(&page.rows, &self.j.rows) {
                return Err(AGAIN.into());
            }
            let mut work = w.clone();
            let p = page.clone();
            let book = self.v.book.clone();
            let generation = self.j.id;
            let (tx, c) = self.drawer.job(&self.j.scan);
            self.drawer.total = 0;
            self.status("현재 목록을 서랍에 담는 중 · 검색을 계속할 수 있어요.");
            thread::spawn(move || {
                background();
                let result = (|| {
                    let mut picks = vec![];
                    let indices = if id == 133 {
                        (0..p.len()).collect()
                    } else {
                        selected
                    };
                    for (j, i) in indices.into_iter().enumerate() {
                        if j % 256 == 0 && !c.tick(0) {
                            return Err("담기 취소".into());
                        }
                        if let Some(r) = p.line(i).and_then(|l| p.file(&l)) {
                            picks.push(pick(r, &from, &book)?)
                        }
                    }
                    let n = picks.len();
                    if n == 0 {
                        return Err("담을 파일이 없어요.".into());
                    }
                    let added = work.add(picks)?;
                    Ok((work, n, added))
                })();
                let _ = tx.send(Reply::Add(generation, result));
            });
            return Ok(());
        }
        let keys = || -> Result<Vec<Arc<Pick>>> {
            if !Arc::ptr_eq(&page.rows, &self.j.rows) {
                return Err(AGAIN.into());
            }
            let indices = if id == 133 {
                (0..page.len()).collect()
            } else {
                selected.clone()
            };
            let mut picked = vec![];
            for i in indices {
                if let Some(r) = page.line(i).and_then(|l| page.file(&l)) {
                    picked.push(pick(r, &from, &self.v.book)?)
                }
            }
            if picked.is_empty() {
                return Err("목록에서 담을 파일을 먼저 선택하세요.".into());
            }
            Ok(picked)
        };
        match id {
            169 => {
                self.drawer.edit(&scope, |w| {
                    let d = w.edit()?;
                    d.favorite = !d.favorite;
                    Ok(())
                })?;
            }
            200..=327 => {
                let i = usize::from(id - 200);
                if !w.drawers.get(i).is_some_and(|d| d.favorite) {
                    return Err("즐겨찾기를 다시 여세요.".into());
                }
                self.drawer.data.work.active = i;
                set(h, 168, "");
                self.drawer.review = None;
            }
            170 => {
                if !self
                    .drawer
                    .editing
                    .as_ref()
                    .is_some_and(|a| Arc::ptr_eq(a, page))
                    || selected.len() != 1
                {
                    return Err("서랍에서 다시 연결할 한 행을 고르세요.".into());
                }
                let d = w.current()?;
                let i = selected[0];
                let old = &d.items[i].key;
                if page
                    .file(&page.items[i])
                    .is_some_and(|r| Key::from(r) == *old)
                {
                    return Err("현재 원본이 확인돼요. 변경됐다면 다시 검사하세요.".into());
                }
                self.drawer.reconnect = Some((d.uid, old.clone()));
                self.fold_drawer();
                self.open_list(10);
                unsafe {
                    SetFocus(ctl(h, 1));
                }
                return Ok(());
            }
            178 => {
                self.drawer.reconnect = None;
                self.drawer_label();
                self.status("다시 연결 취소 · 서랍 유지");
                return Ok(());
            }
            171 => {
                let (uid, old) = self
                    .drawer
                    .reconnect
                    .as_ref()
                    .ok_or("서랍에서 다시 연결할 항목을 먼저 고르세요.")?;
                if selected.len() != 1 {
                    return Err("새 원본 하나만 고르세요.".into());
                }
                let list = keys()?;
                let new = &list[0];
                if !ask(
                    h,
                    &format!(
                        "‘{}’에서 한 항목을 다시 연결할까요?\r\n이전 · {} · {}\r\n선택 · {} · {}\r\n내용 일치는 미확인이에요. 제외와 강사용 표시는 유지돼요. 교재 링크는 고치지 않아요. 다시 준비해 확인하세요.",
                        w.current()?.name,
                        show(&old.path),
                        unit(old.size),
                        show(&new.key.path),
                        unit(new.key.size)
                    ),
                ) {
                    return Ok(());
                }
                let (uid, old) = (*uid, old.clone());
                self.drawer.edit(&scope, |w| w.reconnect(uid, &old, new))?;
                self.drawer.reconnect = None;
            }
            173 => {
                let plan = desk.edition(&input)?.clone();
                if !ask(
                    h,
                    &format!(
                        "{}판의 사본을 다시 읽어 목록과 내용·직접 참조를 확인할까요?\r\n{}\r\n원본 파일은 열지 않으며 사본도 변경하지 않아요.",
                        plan.number,
                        show(&plan.output(true))
                    ),
                ) {
                    return Ok(());
                }
                let (tx, c) = self.drawer.job(&self.j.scan);
                let progress = self.drawer.progress.clone();
                self.drawer.total = plan.parts.len();
                self.drawer.auditing = true;
                let gate = self.j.gate.clone();
                thread::spawn(move || {
                    background();
                    let result = gate
                        .lock()
                        .map_err(|_| "작업 중단".to_string())
                        .and_then(|_g| plan.audit(&scope, &c, &progress));
                    let msg = match result {
                        Ok(()) => {
                            format!("사본 재검수 일치 · {} · 실제 열람 미확인", plan.summary())
                        }
                        Err(e) => format!(
                            "재검수 중단 · {} {}판 · {e} · 사본 유지",
                            plan.name, plan.number
                        ),
                    };
                    let _ = tx.send(Reply::Audit(msg));
                });
                self.status("사본 재검수 중 · 파일을 실행하지 않아요.");
                return Ok(());
            }
            174 => {
                let r = self
                    .drawer
                    .review
                    .as_ref()
                    .filter(|r| r.plan.student)
                    .ok_or("학생용으로 먼저 준비하세요.")?;
                let plan = r.plan.clone();
                let blocked = r.blocked;
                let generation = self.j.view_id;
                self.drawer.total = 0;
                let (tx, c) = self.drawer.job(&self.j.scan);
                thread::spawn(move || {
                    background();
                    let mut p = Page {
                        summary: format!(
                            "학생용 최종 검수 · {} · 해결할 항목 {}",
                            plan.summary(),
                            blocked
                        ),
                        note: format!(
                            "{}\r\n{WARNING}\r\n내보내기 전 최근 준비 결과를 다시 여세요.",
                            plan.checklist()
                        ),
                        ..Default::default()
                    };
                    for part in &plan.parts {
                        if c.stop.load(Ordering::Relaxed) {
                            return;
                        }
                        let note = attention(part);
                        p.items.push(Line {
                            title: show(&part.rel),
                            size: part.pick.key.size,
                            kind: if note.is_empty() {
                                "포함 예정"
                            } else {
                                "직접 검수"
                            }
                            .into(),
                            detail: format!(
                                "{}\r\n{note}\r\n직접 참조 {}개 · 미확인 {}개\r\n{WARNING}",
                                show(&part.rel),
                                part.links.len(),
                                part.unknown
                            ),
                            ..Default::default()
                        });
                    }
                    p.items.sort_by_key(|l| l.kind != "직접 검수");
                    let _ = tx.send(Reply::List(generation, Arc::new(p), false));
                });
                self.status("검수 목록을 만드는 중이에요.");
                return Ok(());
            }
            131 => {
                self.list_drawer();
                return Ok(());
            }
            132 | 133 => {
                let picks = keys()?;
                let num = picks.len();
                let mut added = 0;
                self.drawer.edit(&scope, |w| {
                    added = w.add(picks)?;
                    Ok(())
                })?;
                self.drawer_label();
                self.drawer.feedback = Some(Instant::now());
                let d = self.drawer.data.work.current()?;
                self.status(&format!(
                    "{added}개 담음 · 기존·중복 {}개 · 총 {}개 · {}",
                    num - added,
                    d.items.len(),
                    d.name
                ));
                return Ok(());
            }
            134 | 135 | 136 | 153 => {
                let list = match id {
                    136 => w.current()?.items.clone(),
                    153 => desk
                        .last()
                        .ok_or("지난 판이 없어요.")?
                        .parts
                        .iter()
                        .map(|p| p.pick.clone())
                        .collect(),
                    _ => vec![],
                };
                self.drawer.edit(&scope, |w| {
                    if id == 135 {
                        w.rename(input)
                    } else {
                        w.create(input, list)
                    }
                })?;
                set(h, 168, "")
            }
            137..=142 | 165 => {
                if !self
                    .drawer
                    .editing
                    .as_ref()
                    .is_some_and(|a| Arc::ptr_eq(a, page))
                    || selected.is_empty()
                {
                    return Err("서랍 펼치기에서 편집할 행을 선택하세요.".into());
                }
                let mut ids = selected.iter().copied().collect::<HashSet<_>>();
                let mut refreshed = HashMap::new();
                if id == 142 {
                    for &i in &ids {
                        let r = page
                            .file(&page.items[i])
                            .ok_or("원본 미확인 · 다시 검사하세요.")?;
                        refreshed.insert(i, pick(r, "현재 파일 재확인", &self.v.book)?);
                    }
                }
                if id == 165 {
                    let list = selected
                        .iter()
                        .map(|&i| w.current().unwrap().items[i].clone())
                        .collect();
                    let target = w
                        .drawers
                        .iter()
                        .position(|d| d.name == input && d.uid != w.current().unwrap().uid)
                        .ok_or("이름 칸에 다른 서랍의 이름을 입력하세요.")?;
                    self.drawer.edit(&scope, |w| {
                        w.active = target;
                        w.add(list)?;
                        Ok(())
                    })?;
                } else {
                    self.drawer.edit(&scope, |w| {
                        let items = &mut w.edit()?.items;
                        if id == 139 {
                            for &i in selected.iter().rev() {
                                items.remove(i);
                            }
                        } else if id <= 138 {
                            let mut order = selected.clone();
                            if id == 138 {
                                order.reverse()
                            }
                            for i in order {
                                let j = if id == 137 {
                                    i.saturating_sub(1)
                                } else {
                                    i + 1
                                };
                                if j < items.len() && !ids.contains(&j) {
                                    items.swap(i, j);
                                    ids.remove(&i);
                                    ids.insert(j);
                                }
                            }
                        } else {
                            for i in ids {
                                let p = Arc::make_mut(&mut items[i]);
                                match id {
                                    140 => p.omit = !p.omit,
                                    141 => p.teacher = !p.teacher,
                                    _ => {
                                        p.key = refreshed[&i].key.clone();
                                        p.teacher |= refreshed[&i].teacher;
                                    }
                                }
                            }
                        }
                        Ok(())
                    })?
                }
            }
            143 => {
                if ask(
                    h,
                    "이 서랍에서만 모두 뺄까요? 원본과 확정한 판은 그대로예요.",
                ) {
                    self.drawer.edit(&scope, |w| {
                        w.edit()?.items.clear();
                        Ok(())
                    })?
                }
            }
            144 | 145 => {
                let d = &mut self.drawer;
                if id == 144 {
                    let old = d.past.pop_back().ok_or("되돌릴 편집이 없어요.")?;
                    d.future.push(std::mem::replace(&mut d.data.work, old))
                } else {
                    let old = d.future.pop().ok_or("다시 실행할 편집이 없어요.")?;
                    d.past.push_back(std::mem::replace(&mut d.data.work, old))
                }
                d.review = None
            }
            146 | 147 | 152 | 155 | 172 => {
                let parent = (!matches!(id, 155 | 172)).then(|| PathBuf::from(get(h, 2)));
                let mut data = desk.clone();
                let mut against = None;
                if id == 172 {
                    let target = desk.edition(&input)?.clone();
                    against = Some(target.number);
                    data.editions = vec![target];
                }
                let student = if matches!(id, 155 | 172) {
                    data.last().is_none_or(|p| p.student)
                } else if id == 152 {
                    desk.last().ok_or("지난 판이 없어요.")?.student
                } else {
                    id != 147
                };
                let (view, rows, gate, generation) = (
                    self.v.clone(),
                    self.j.rows.clone(),
                    self.j.gate.clone(),
                    self.j.view_id,
                );
                self.drawer.review = None;
                self.drawer.total = 0;
                let (tx, c) = self.drawer.job(&self.j.scan);
                thread::spawn(move || {
                    background();
                    let result = gate
                        .lock()
                        .map_err(|_| "분석 중단".into())
                        .and_then(|_g| prepare(&data, &view, rows, parent, student, id == 152, &c));
                    let result = result.map(|mut r| {
                        if let Some(number) = against
                            && let Some(p) = Arc::get_mut(&mut r.page)
                        {
                            p.summary = format!("{number}판과 현재 서랍 비교 · 해결할 항목 {} · 제안 {}개 · 현재 {}개",r.blocked,r.suggest.len(),r.plan.parts.len());
                            p.note = format!(
                                "{number}판 기준 · 비교 전용 · 새 판은 다시 준비하세요.\r\n{}",
                                p.note
                            );
                        }
                        Box::new(r)
                    });
                    let _ = tx.send(Reply::Preview(generation, result));
                });
                self.status("판본 준비 중 · 사본을 만들지 않아요.");
                return Ok(());
            }
            148 => {
                let add = self
                    .drawer
                    .review
                    .as_ref()
                    .ok_or("먼저 연결 제안을 받으세요.")?
                    .suggest
                    .clone();
                if add.is_empty() {
                    return Err("새로 담을 참조 제안이 없어요.".into());
                }
                if !ask(
                    h,
                    &format!(
                        "제안한 {}개를 담을까요? 다시 준비해 연결을 확인하세요.",
                        add.len()
                    ),
                ) {
                    return Ok(());
                }
                self.drawer.edit(&scope, |w| w.add(add).map(|_| ()))?;
            }
            149 | 150 | 161 => return self.export_drawer(id, scope, page),
            151 => {
                self.history_page();
                return Ok(());
            }
            154 => {
                let p = desk.pending.as_ref().ok_or("중단 계획이 없어요.")?;
                if ask(
                    h,
                    &format!(
                        "재개 계획을 해제할까요? 준비중 폴더는 그대로 남아요. 직접 확인한 후 정리하세요.\r\n{}",
                        show(&p.output(false))
                    ),
                ) {
                    self.drawer.data.pending = None;
                    self.drawer.data.event("재개 계획 해제 · 사본 유지".into())
                }
            }
            156..=159 => {
                if id != 156 {
                    let picks = keys()?;
                    if picks.iter().any(|p| {
                        !["jpg", "jpeg", "png", "heic", "webp", "gif", "avif", "heif"].contains(
                            &p.key
                                .path
                                .extension()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_ascii_lowercase()
                                .as_str(),
                        )
                    }) {
                        return Err("사진만 선택하세요.".into());
                    }
                    let day = crate::visual::day(&input.replace('-', ""));
                    if id == 157 && day.is_none()
                        || id == 158 && (input.is_empty() || input.len() > 180)
                    {
                        return Err("서랍 이름 칸에 날짜 8자리 또는 행사 이름을 입력하세요.".into());
                    }
                    self.drawer.edit(&scope, |w| {
                        let mut m = std::mem::take(&mut w.calendar)
                            .into_iter()
                            .map(|(k, d, e)| (k, (d, e)))
                            .collect::<BTreeMap<_, _>>();
                        for p in picks {
                            let value = m.entry(p.key.clone()).or_default();
                            match id {
                                157 => value.0 = day.clone().unwrap(),
                                158 => value.1 = input.clone(),
                                _ => {
                                    m.remove(&p.key);
                                }
                            }
                        }
                        w.calendar = m.into_iter().map(|(k, (d, e))| (k, d, e)).collect();
                        Ok(())
                    })?;
                    set(h, 168, "");
                }
                self.calendar();
                return Ok(());
            }
            160 => {
                let p = self
                    .drawer
                    .review
                    .as_ref()
                    .ok_or("먼저 준비하세요.")?
                    .page
                    .clone();
                self.panel(p, false);
                return Ok(());
            }
            164 => {
                let a = unsafe { SendMessageW(ctl(h, 164), CB_GETCURSEL, 0, 0) } as usize;
                if a >= w.drawers.len() {
                    return Err("서랍을 고르세요.".into());
                }
                self.drawer.data.work.active = a;
                set(h, 168, "");
                self.drawer.review = None;
            }
            166 => {
                if ask(
                    h,
                    "창에서 판본과 이력만 잊을까요? 사본과 저장 기록은 유지돼요. 저장 기록도 바꾸려면 다시 저장하세요.",
                ) {
                    self.drawer.data.editions.clear();
                    self.drawer.data.log.clear();
                    self.drawer.review = None
                }
            }
            _ => return Ok(()),
        }
        self.list_drawer();
        Ok(())
    }

    fn calendar(&mut self) {
        let mut page = Page {
            rows: self.j.rows.clone(),
            ..Default::default()
        };
        let edits = self
            .drawer
            .data
            .work
            .calendar
            .iter()
            .map(|(k, d, e)| (k, (d.as_str(), e.as_str())))
            .collect::<BTreeMap<_, _>>();
        let mut days = BTreeMap::new();
        for (n, r) in page.rows.iter().enumerate() {
            if !matches!(
                r.ext.as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "heic" | "gif" | "avif" | "heif"
            ) || r.sensitive()
            {
                continue;
            }
            let key = Key::from(r.as_ref());
            let info = self.v.photos.get(&key);
            let shot = info.map_or("", |p| &p.taken);
            let (virtual_day, event) = edits.get(&key).copied().unwrap_or_default();
            let (day, why) = if !virtual_day.is_empty() {
                (virtual_day, "가상 보정")
            } else if !shot.is_empty() {
                (shot, "촬영")
            } else {
                ("날짜 미상", "사진 분석 필요 또는 촬영일 미상")
            };
            *days.entry(day.to_string()).or_insert(0) += 1;
            let detail = format!(
                "{why} · 원본 촬영일 {shot}\r\n행사 {event} · 기기 {}\r\n날짜·행사만 가상으로 바꿔요. 이름 칸에 날짜 8자리 또는 행사명을 쓰고 서랍 도구에서 적용하세요.",
                info.map_or("", |p| &p.device)
            );
            page.items.push(Line {
                index: Some(n),
                title: format!(
                    "{day}  {event}  {}",
                    r.path.file_name().unwrap_or_default().to_string_lossy()
                ),
                kind: why.into(),
                detail,
                size: r.meta.size,
                ..Default::default()
            });
        }
        page.items.sort_by(|a, b| a.title.cmp(&b.title));
        page.summary = format!(
            "사진 달력 {}장 · 날짜·행사순 · 원본은 그대로예요.",
            page.len()
        );
        page.note = "날짜별 장수 · 날짜 오른쪽은 사진 수예요.\r\n".into();
        let mut month = "";
        for (day, count) in &days {
            if let Some(m) = day.get(..7)
                && month != m
            {
                month = m;
                page.note += &format!("\r\n{month}\r\n월  화  수  목  금  토  일\r\n");
                let y = month[..4].parse::<usize>().unwrap_or(2000);
                let m = month[5..].parse::<usize>().unwrap_or(1);
                let y = y - usize::from(m < 3);
                let month_start =
                    (y + y / 4 - y / 100 + y / 400 + [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][m - 1])
                        % 7;
                page.note += &"　   ".repeat(month_start);
                for d in 1..=31 {
                    let key = format!("{month}-{d:02}");
                    if crate::visual::day(&key.replace('-', "")).is_none() {
                        break;
                    }
                    page.note += &if days.contains_key(&key) {
                        format!("{d:02}  ")
                    } else {
                        " ·    ".to_owned()
                    };
                    if (month_start + d).is_multiple_of(7) {
                        page.note += "\r\n"
                    }
                }
                page.note += "\r\n"
            }
            page.note += &format!("{day}   {count}장\r\n");
        }
        self.panel(Arc::new(page), false)
    }
    fn export_drawer(&mut self, id: u16, scope: Scope, page: &Arc<Page>) -> Result<()> {
        let resume = id == 150;
        let plan = if resume {
            self.drawer
                .data
                .pending
                .as_ref()
                .ok_or("이 창 또는 불러온 기록에 중단 계획이 없어요.")?
        } else {
            if self.drawer.data.pending.is_some() {
                return Err("중단된 판을 먼저 이어가거나 계획을 해제하세요.".into());
            }
            let review = self
                .drawer
                .review
                .as_ref()
                .filter(|r| Arc::ptr_eq(&r.page, page))
                .ok_or("준비 결과를 먼저 열어 실제 목록을 확인하세요.")?;
            if review.blocked > 0 || review.plan.parent.as_os_str().is_empty() {
                return Err("누락·변경·강사용 표시와 목적지를 확인한 뒤 다시 준비하세요.".into());
            }
            if local(&PathBuf::from(get(self.h, 2))).ok().as_ref() != Some(&review.plan.parent) {
                return Err("목적지가 바뀌었어요. 다시 준비하세요.".into());
            }
            review.plan.as_ref()
        };
        if plan.student {
            let teachers = self
                .drawer
                .data
                .work
                .drawers
                .iter()
                .flat_map(|d| &d.items)
                .filter(|p| p.teacher)
                .map(|p| &p.key.path)
                .collect::<HashSet<_>>();
            if plan.parts.iter().any(|p| {
                teachers.contains(&p.pick.key.path)
                    || self
                        .v
                        .book
                        .tags
                        .get(&p.pick.key)
                        .is_some_and(|ts| ts.iter().any(|t| teacher(t)))
            }) {
                return Err("강사용 표시가 있어요. 계획을 해제하고 다시 준비하세요.".into());
            }
        }
        if resume && plan.student {
            let draft = self
                .drawer
                .data
                .work
                .drawers
                .iter()
                .find(|d| d.uid == plan.uid)
                .ok_or("원래 서랍을 찾을 수 없어요. 새로 준비하세요.")?;
            let included = draft
                .items
                .iter()
                .filter(|p| !p.omit)
                .map(|p| (&p.key.path, &p.key))
                .collect::<HashMap<_, _>>();
            if included.len() != plan.parts.len()
                || plan
                    .parts
                    .iter()
                    .any(|p| included.get(&p.pick.key.path).copied() != Some(&p.pick.key))
            {
                return Err(
                    "중단 후 학생용 포함 목록이 달라졌어요. 계획을 해제하고 다시 준비하세요."
                        .into(),
                );
            }
        }
        let persist = id == 161 || resume && plan.persist && self.record.is_some();
        let policy = if persist {
            "모음·서랍·판본·대상 경로와 재개 기록을 이 PC에 보호 저장해요. 기존 이름 목록은 유지해요. 저장 기록 지우기 전까지 남아요."
        } else {
            "이 창에서만 기억해요. 닫으면 새 중단 기록을 복구할 수 없어요."
        };
        if !ask(
            self.h,
            &format!(
                "{}\r\n{}\r\n{}\r\n{WARNING}\r\n{policy}\r\n중단 시 준비중 폴더가 남아요. 확인한 목록으로 {}할까요?",
                plan.summary(),
                show(&plan.output(true)),
                if plan.student {
                    format!(
                        "학생용 · 제외·누락과 직접 검수할 자료를 확인했나요?\r\n{}",
                        plan.checklist()
                    )
                } else {
                    "일반 사본 · 강사용 포함 가능".to_owned()
                },
                if resume {
                    "검증 후 재개"
                } else {
                    "내보내기"
                }
            ),
        ) {
            return Ok(());
        }
        let mut plan = plan.clone();
        plan.persist = persist;
        self.drawer.total = plan.parts.len();
        let mut desk = self.drawer.data.clone();
        let mut expected = self.record;
        let gate = self.j.gate.clone();
        let mut save = if persist {
            if !crate::collections::complete(&self.j.report) {
                return Err("전체 검사를 마친 뒤 저장하세요.".into());
            }
            let dir = memory::location()?;
            if self
                .v
                .roots
                .iter()
                .any(|(p, _)| dir.starts_with(p) || p.starts_with(&dir))
            {
                return Err("기록 위치와 범위가 겹쳐요.".into());
            }
            let mut r = memory::Record::snapshot(
                scope.clone(),
                &self.v.book,
                &self.j.rows,
                self.previous.is_some(),
            )?;
            r.list = self.previous.clone();
            Some((dir, r))
        } else {
            None
        };
        self.drawer.review = None;
        let (tx, c) = self.drawer.job(&self.j.scan);
        let progress = self.drawer.progress.clone();
        thread::spawn(move || {
            background();
            let mut store = |desk: &Desk| -> Result<()> {
                if let Some((dir, r)) = &mut save {
                    r.desk = desk.clone();
                    expected = memory::save(dir, Some(r), expected)?;
                }
                Ok(())
            };
            let mut writing = false;
            let result = (|| -> Result<()> {
                let _guard = gate.lock().map_err(|_| "분석 중단")?;
                if !c.tick(0) {
                    return Err("취소".into());
                }
                if !resume {
                    plan.begin(&scope)?
                }
                desk.pending = Some(plan.clone());
                desk.event(format!(
                    "{} · {} · 준비중 {}",
                    if resume { "재개" } else { "시작" },
                    plan.summary(),
                    show(&plan.output(false))
                ));
                store(&desk)?;
                writing = true;
                plan.run(&scope, &c, &progress)
            })();
            let mut msg = match result {
                Ok(()) => {
                    desk.pending = None;
                    let s = format!(
                        "내용 대조 완료 · 지원 참조 재확인 · 실제 열람 미확인 · {} · 복사 {} B · 재사용 {} B",
                        plan.summary(),
                        plan.copied,
                        plan.reused
                    );
                    desk.editions.push(Arc::new(plan));
                    s
                }
                Err(e) => {
                    let s = format!(
                        "중단 · {}개 대조 · {e} · 판본과 내보내기 → 실패·중단된 판 재시도",
                        plan.checked
                    );
                    if plan.stage_id.is_some() {
                        desk.pending = Some(plan)
                    }
                    s
                }
            };
            desk.event(msg.clone());
            if writing && let Err(e) = store(&desk) {
                msg = format!("최종 기록 저장 실패 · {e} · {msg}")
            }
            let _ = tx.send(Reply::Export(Box::new(desk), expected, msg));
        });
        self.status("사본 준비 중 · 취소 후 검증하여 이어갈 수 있어요.");
        Ok(())
    }
    pub(super) fn drawer_pump(&mut self, progress: bool) {
        let Some(rx) = &self.drawer.task else { return };
        let reply = match rx.try_recv() {
            Ok(reply) => reply,
            Err(mpsc::TryRecvError::Empty) => {
                if progress && !self.busy {
                    let n = self.drawer.progress.load(Ordering::Relaxed);
                    let total = self.drawer.total;
                    let phase = if self.drawer.auditing {
                        "사본 재검수"
                    } else if total == 0 {
                        "목록·판본 준비"
                    } else if n < total {
                        "복사·내용 대조"
                    } else {
                        "사본·교재 참조 재확인"
                    };
                    self.status(&format!(
                        "{} · {phase} {n}/{} · {} 읽음",
                        if self.j.scan.pause.load(Ordering::Relaxed) {
                            "일시 정지"
                        } else {
                            "서랍 작업"
                        },
                        if self.drawer.auditing {
                            total
                        } else {
                            total * 2
                        },
                        unit(self.drawer.ctrl.bytes.load(Ordering::Relaxed))
                    ))
                }
                return;
            }
            Err(_) => {
                self.drawer.task = None;
                self.status("서랍 작업 중단 · 사본과 저장 기록을 확인하세요.");
                return;
            }
        };
        self.drawer.task = None;
        match reply {
            Reply::Audit(msg) => {
                self.drawer.data.event(msg.clone());
                if self.drawer.open {
                    self.history_page()
                }
                self.status(&msg);
            }
            Reply::Add(id, result) => {
                if id != self.j.id || self.drawer.ctrl.stop.load(Ordering::Relaxed) {
                    self.status("담기 취소");
                    return;
                }
                let scope = Scope::new(&self.v.roots, &self.j.report);
                match result.and_then(|(work, n, added)| {
                    self.drawer.edit(&scope, |w| {
                        *w = work;
                        Ok(())
                    })?;
                    Ok((n, added))
                }) {
                    Ok((n, added)) => {
                        self.drawer_label();
                        self.drawer.feedback = Some(Instant::now());
                        if let Ok(d) = self.drawer.data.work.current() {
                            self.status(&format!(
                                "{added}개 담음 · 기존·중복 {}개 · 총 {}개 · {}",
                                n - added,
                                d.items.len(),
                                d.name
                            ))
                        }
                    }
                    Err(e) => self.status(&e),
                }
            }
            Reply::List(id, p, editing) => {
                if id == self.j.view_id && !self.drawer.ctrl.stop.load(Ordering::Relaxed) {
                    self.panel(p, editing)
                } else if !self.busy {
                    self.status("서랍 표시 취소 · 검색 결과를 유지합니다.")
                }
            }
            Reply::Preview(generation, Ok(review))
                if !self.drawer.ctrl.stop.load(Ordering::Relaxed)
                    && Arc::ptr_eq(&review.page.rows, &self.j.rows) =>
            {
                let p = review.page.clone();
                self.drawer.review = Some(*review);
                if self.j.view_id == generation {
                    self.panel(p, false)
                } else {
                    self.status("준비 완료 · 서랍 도구에서 최근 준비 결과를 여세요.")
                }
            }
            Reply::Preview(_, Err(e)) => self.status(&e),
            Reply::Preview(_, _) => self.status("준비 취소 · 다시 준비하세요."),
            Reply::Export(desk, m, msg) => {
                self.drawer.data = *desk;
                self.record = m;
                if self.drawer.open {
                    self.history_page()
                }
                self.status(&msg)
            }
        }
    }
}
fn background() {
    unsafe {
        use windows_sys::Win32::System::Threading::*;
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}
