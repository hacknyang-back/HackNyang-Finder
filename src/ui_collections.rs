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
    fn open_list(&mut self, mode: u16) {
        self.v.mode = mode;
        self.v.col = -1;
        self.v.selected.clear();
        self.v.content.clear();
        self.v.text = get(self.h, 1).to_string_lossy().into_owned();
        self.refresh()
    }
    pub(super) fn collection(&mut self, id: u16, p: &Page) -> Result<(), String> {
        let h = self.h;
        if id == 63 {
            let open = get(h, 63) != "파일 도구";
            set(
                h,
                63,
                if open {
                    "파일 도구"
                } else {
                    "모아 보기"
                },
            );
            layout(h, self.big, &mut self.fonts, false);
            if open {
                self.status("같은 파일을 여러 모음에 넣어도 복사되지 않아요. 이름을 입력하고 고정 또는 자동을 고르세요.")
            }
            return Ok(());
        }
        if id == 87 {
            unsafe {
                let menu = CreatePopupMenu();
                for (cmd, label) in [
                    (48, "선택한 폴더 전체에서 문장 찾기"),
                    (50, "관련 버전"),
                    (49, "문서 비교"),
                    (53, "음악 비교"),
                    (60, "그림 비교"),
                    (61, "영상 비교"),
                    (62, "나란히 보기"),
                    (20, "원본 경로 복사"),
                    (63, "파일 도구로 전환"),
                ] {
                    AppendMenuW(menu, MF_STRING, cmd, wide(label).as_ptr());
                }
                let mut r = RECT::default();
                GetWindowRect(ctl(h, 87), &mut r);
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
            69..=72 | 80 | 81 | 86 => {
                if self.busy || !Arc::ptr_eq(&p.rows, &self.j.rows) {
                    return Err("목록이 바뀌었어요. 다시 선택하세요.".into());
                }
                let s = selection(h, p);
                if s.keys.iter().any(|k| {
                    self.j
                        .rows
                        .iter()
                        .find(|r| r.path == k.path)
                        .is_none_or(|r| r.sensitive())
                }) {
                    return Err("민감한 경로는 모음에서 제외합니다.".into());
                }
                self.history
                    .apply(&mut self.v.book, |b| b.mark(&scope, s.keys.clone(), id))?;
                self.restore = Some(s);
                if id <= 72 {
                    next = 68
                } else if id == 86 {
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
                        old.iter().any(|x| x.matches(r)),
                        q.iter().any(|x| x.matches(r)),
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
