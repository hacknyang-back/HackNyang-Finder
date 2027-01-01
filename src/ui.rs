//! Win32 메시지 루프. 창 콜백과 작업 결과 처리를 분리한다.

#[path = "ui_collections.rs"]
mod albums;
#[path = "ui_drawer.rs"]
mod drawer_ui;
#[path = "ui_grid.rs"]
mod grid;
#[path = "ui_viewer.rs"]
mod viewer;
use crate::{model::*, scan::*};
use std::{
    cell::RefCell,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Arc, atomic::Ordering},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, DataExchange::*, LibraryLoader::*, Memory::*},
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

thread_local! {
    static COMPOSING:std::cell::Cell<HWND>=const{std::cell::Cell::new(null_mut())};
    static PAGE: RefCell<Arc<Page>> = RefCell::default();
    static QUEUE: RefCell<Vec<(u16, i32)>> = const { RefCell::new(vec![]) };
}

const WAKE: u32 = WM_APP + 3;
fn post(h: HWND, cmd: u16, arg: i32) {
    QUEUE.with_borrow_mut(|q| {
        // 다른 스레드의 SendMessage로 들어온 명령도 GetMessage를 깨워야 한다.
        if q.is_empty() {
            unsafe { PostMessageW(h, WAKE, 0, 0) };
        }
        q.push((cmd, arg));
    })
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            WM_GETMINMAXINFO => {
                let min = &mut (*(l as *mut MINMAXINFO)).ptMinTrackSize;
                let dpi = GetDpiForWindow(h) as i32;
                min.x = 886 * dpi / 96;
                min.y = 674 * dpi / 96;
            }
            WM_DESTROY => PostQuitMessage(0),
            WM_SIZE if IsWindowVisible(h) != 0 && w != SIZE_MINIMIZED as usize => {
                if !QUEUE.with_borrow(|q| q.iter().any(|(id, _)| matches!(id, 90 | 91))) {
                    post(h, 90, 0)
                }
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                post(h, 91, 0);
                return DefWindowProcW(h, msg, w, l);
            }
            WM_DPICHANGED => {
                let r = &*(l as *const RECT);
                MoveWindow(h, r.left, r.top, r.right - r.left, r.bottom - r.top, 1);
                post(h, 91, 0)
            }
            WM_COMMAND => {
                let id = w as u16;
                if id == 164 && w >> 16 == CBN_SELCHANGE as usize {
                    post(h, 164, 0);
                } else if id == 65 && w >> 16 == CBN_SELCHANGE as usize {
                    post(h, 68, 0);
                } else if w >> 16 == 0 || matches!(id, 1 | 36) && (w >> 16) == EN_CHANGE as usize {
                    post(h, id, 0);
                }
            }
            WM_DROPFILES => {
                let drop = w as HDROP;
                let mut b = vec![0; 32768];
                if DragQueryFileW(drop, 0, b.as_mut_ptr(), 32768) > 0 {
                    SetWindowTextW(GetDlgItem(h, 2), b.as_ptr());
                    post(h, 92, 0)
                }
                DragFinish(drop)
            }
            WM_NOTIFY if l != 0 => {
                let hdr = &*(l as *const NMHDR);
                if hdr.idFrom == 5 {
                    match hdr.code {
                        LVN_GETDISPINFOW => {
                            let i = &mut (*(l as *mut NMLVDISPINFOW)).item;
                            if i.mask & LVIF_IMAGE != 0 && i.iItem >= 0 {
                                i.iImage = grid::image(h, i.iItem as usize)
                            }
                            if i.mask & LVIF_TEXT != 0 && i.cchTextMax > 0 && !i.pszText.is_null() {
                                let s = PAGE.with_borrow(|p| p.cell(i.iItem as _, i.iSubItem));
                                let mut n = 0;
                                for c in s.encode_utf16().take(i.cchTextMax as usize - 1) {
                                    *i.pszText.add(n) = c;
                                    n += 1
                                }
                                *i.pszText.add(n) = 0
                            }
                        }
                        LVN_COLUMNCLICK => post(h, 93, (*(l as *const NMLISTVIEW)).iSubItem),
                        LVN_ITEMCHANGED | LVN_ODSTATECHANGED => post(h, 94, 0),
                        _ => (),
                    }
                }
            }
            WM_TIMER | WAKE => (),
            _ => return DefWindowProcW(h, msg, w, l),
        }
        0
    }
}

fn ctl(h: HWND, n: u16) -> HWND {
    unsafe { GetDlgItem(h, n as _) }
}

fn set(h: HWND, n: u16, s: &str) {
    unsafe {
        if matches!(n, 6 | 7 | 9) && get(h, n) == s {
            return;
        }
        SetWindowTextW(ctl(h, n), wide(s).as_ptr());
    }
}

fn get(h: HWND, n: u16) -> OsString {
    unsafe {
        let a = ctl(h, n);
        let mut v = vec![0; GetWindowTextLengthW(a) as usize + 1];
        let len = GetWindowTextW(a, v.as_mut_ptr(), v.len() as _);
        OsString::from_wide(&v[..len as usize])
    }
}

fn choose(h: HWND) -> Option<OsString> {
    unsafe {
        let bi = BROWSEINFOW {
            hwndOwner: h,
            lpszTitle: if get(h, 119).to_string_lossy().starts_with("서랍 도구") {
                w!("새 판을 만들 상위 폴더를 고르세요. 검사 범위 밖이어야 합니다.")
            } else {
                w!("검사할 로컬 폴더를 선택하세요")
            },
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_NONEWFOLDERBUTTON,
            ..Default::default()
        };
        let init = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        let item = SHBrowseForFolderW(&bi);
        if item.is_null() {
            if init >= 0 {
                CoUninitialize();
            }
            return None;
        }
        let mut buf = vec![0; 32768];
        let ok = SHGetPathFromIDListEx(item, buf.as_mut_ptr(), 32768, 0);
        CoTaskMemFree(item.cast());
        if init >= 0 {
            CoUninitialize();
        }
        (ok != 0)
            .then(|| OsString::from_wide(&buf[..buf.iter().position(|&n| n == 0).unwrap_or(0)]))
    }
}

fn copy(h: HWND, s: OsString) {
    unsafe {
        let v = wide(s);
        if OpenClipboard(h) == 0 {
            return;
        }
        let m = GlobalAlloc(GMEM_MOVEABLE, 2 * v.len());
        if !m.is_null() {
            let d = GlobalLock(m);
            if !d.is_null() {
                std::ptr::copy_nonoverlapping(v.as_ptr(), d.cast(), v.len());
                GlobalUnlock(m);
                EmptyClipboard();
                if SetClipboardData(13, m).is_null() {
                    GlobalFree(m);
                }
            } else {
                GlobalFree(m);
            }
        }
        CloseClipboard();
    }
}

fn selected(h: HWND) -> Vec<usize> {
    unsafe {
        let mut i = -1;
        let mut a = vec![];
        loop {
            i = SendMessageW(ctl(h, 5), LVM_GETNEXTITEM, i as _, LVNI_SELECTED as _);
            if i < 0 {
                break;
            }
            a.push(i as usize)
        }
        a
    }
}

fn composing(h: HWND) -> bool {
    if !h.is_null() && COMPOSING.with(|slot| slot.get() == h) {
        return true;
    }
    use windows_sys::Win32::UI::Input::Ime::*;
    unsafe {
        let ctx = ImmGetContext(h);
        if ctx.is_null() {
            return false;
        }
        let active = ImmGetCompositionStringW(ctx, GCS_COMPSTR, null_mut(), 0) > 0;
        ImmReleaseContext(h, ctx);
        active
    }
}

unsafe extern "system" fn on_edit(
    h: HWND,
    m: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    if matches!(
        m,
        WM_IME_STARTCOMPOSITION | WM_IME_ENDCOMPOSITION | WM_NCDESTROY
    ) {
        COMPOSING.with(|slot| {
            slot.set(if m == WM_IME_STARTCOMPOSITION {
                h
            } else {
                null_mut()
            })
        });
    }
    let result = unsafe { DefSubclassProc(h, m, w, l) };
    if matches!(m, WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION) && unsafe { GetDlgCtrlID(h) } == 1 {
        post(unsafe { GetParent(h) }, 1, 0);
    }
    result
}

fn controls(h: HWND) {
    create_controls(h, None);
    #[cfg(test)]
    create_controls(h, Some(std::ptr::null_mut()));
}
fn create_controls(h: HWND, extra: Option<HFONT>) {
    unsafe {
        for (id, title) in [
            (1, ""),
            (2, ""),
            (3, "폴더 선택…"),
            (4, "범위 추가"),
            (5, ""),
            (6, "검색냥   /   파일 찾기"),
            (
                7,
                "어디에서 찾을까요? 폴더를 고르거나 여기에 끌어 놓으세요.",
            ),
            (8, ""),
            (9, ""),
            (13, "똑같은 파일 찾기"),
            (31, "정리 계획 보기"),
            (32, "남길 파일 지정"),
            (33, "그룹 제외"),
            (34, "선택만 비교"),
            (35, "두 볼륨에 보존"),
            (36, ""),
            (37, "왜 같나요?"),
            (38, "결과 복사"),
            (39, "이 폴더 보호"),
            (40, "내역과 복원"),
            (41, "규칙 초기화"),
            (42, "백업 후보"),
            (43, "목표 용량"),
            (44, "범위 기억"),
            (45, "기억한 범위"),
            (46, "보관 위치…"),
            (47, "같은 볼륨"),
            (48, "문서 속 글자 찾기"),
            (49, "문서 비교"),
            (50, "관련 버전"),
            (51, "공백 완화 꺼짐"),
            (52, "상세 보기"),
            (53, "음악 비교"),
            (54, "음향 지문 꺼짐"),
            (55, "A 듣기"),
            (56, "B 듣기"),
            (57, "중지"),
            (58, "차이 A"),
            (59, "차이 B"),
            (60, "그림 비교"),
            (61, "영상 비교"),
            (62, "나란히 보기"),
            (10, "파일 찾기"),
            (11, "용량 많이 쓰는 것 보기"),
            (12, "두 폴더 비교"),
            (29, "보호 추가"),
            (30, "제외 추가"),
            (14, "글씨 크게"),
            (15, "다시 검사"),
            (16, "일시 정지"),
            (17, "취소"),
            (18, "조용히 검사"),
            (19, "범위 비우기"),
            (20, "경로 복사"),
            (21, "폴더에서 보기"),
            (22, "평문 찾기"),
            (23, "저장"),
            (24, "불러오기"),
            (25, "선택 범위"),
            (26, "상세 정보"),
            (27, "이름 · 조건"),
            (28, "폴더 경로"),
            (63, "모아 보기"),
            (64, ""),
            (65, ""),
            (66, "새 고정 모음"),
            (67, "새 자동 모음"),
            (68, "내 모음"),
            (69, "모음에 넣기"),
            (70, "여기서 빼기"),
            (71, "조건대로"),
            (72, "대표·기준 지정"),
            (73, "이름 변경"),
            (74, "복제"),
            (75, "모음만 삭제"),
            (76, "되돌리기"),
            (77, "다시 실행"),
            (78, "검토함"),
            (79, "지난번 이후"),
            (80, "검토 끝"),
            (81, "나중에"),
            (82, "전체 확인"),
            (83, "종류별 보기"),
            (84, "사진"),
            (85, "교재"),
            (86, "별개 자료"),
            (87, "도구 더보기"),
            (88, "조건 바꾸기"),
            (89, "뒤로"),
            (117, "파일 도구"),
            (118, "선택 작업"),
            (119, "작업 서랍 ▾"),
            (134, "새 서랍"),
            (135, "이름 변경"),
            (139, "빼기"),
            (140, "제외 전환"),
            (146, "학생용 준비"),
            (147, "일반 준비"),
            (149, "내보내기"),
            (151, "작업 이력"),
            (162, "접기"),
            (164, ""),
            (168, ""),
        ] {
            let home = matches!(id,1..=10|14..=19|22..=30|44|45|48|52|63|117..=119);
            if home == extra.is_some() {
                continue;
            }
            let (class, style, ex) = match id {
                65 | 164 => (
                    w!("COMBOBOX"),
                    (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32 | WS_VSCROLL,
                    0,
                ),
                1 | 2 | 36 | 64 | 168 => (w!("EDIT"), ES_AUTOHSCROLL as u32, WS_EX_CLIENTEDGE),
                8 | 9 => (
                    w!("EDIT"),
                    (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL) as u32 | WS_VSCROLL,
                    WS_EX_CLIENTEDGE,
                ),
                5 => (
                    WC_LISTVIEWW,
                    LVS_REPORT | LVS_OWNERDATA | LVS_SHOWSELALWAYS,
                    WS_EX_CLIENTEDGE,
                ),
                6 | 7 | 25..=28 | 43 => (w!("STATIC"), 0, 0),
                _ => (w!("BUTTON"), 0, 0),
            };
            let control = CreateWindowExW(
                ex,
                class,
                wide(title).as_ptr(),
                WS_CHILD | WS_TABSTOP | style,
                0,
                0,
                4,
                4,
                h,
                id as usize as HMENU,
                null_mut(),
                null(),
            );
            if let Some(font) = extra {
                SendMessageW(control, WM_SETFONT, font as _, 0);
            }
        }
        if extra.is_some() {
            for id in [36, 64, 168] {
                SetWindowSubclass(ctl(h, id), Some(on_edit), 1, 0);
            }
            SendMessageW(ctl(h, 36), EM_SETCUEBANNER, 1, w!("목표 1GiB") as _);
            SendMessageW(
                ctl(h, 168),
                EM_SETCUEBANNER,
                1,
                w!("이름 · 날짜 · 행사 · 판 번호") as _,
            );
            SendMessageW(ctl(h, 64), EM_SETCUEBANNER, 1, w!("모음 이름 입력") as _);
            return;
        }
        let list = ctl(h, 5);
        SendMessageW(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP) as _,
        );
        for (i, title) in ["파일 이름", "크기", "구분", "수정일", "전체 경로"]
            .iter()
            .enumerate()
        {
            let mut name = wide(title);
            let col = LVCOLUMNW {
                mask: LVCF_TEXT | LVCF_WIDTH,
                cx: 120,
                pszText: name.as_mut_ptr(),
                ..Default::default()
            };
            SendMessageW(list, LVM_INSERTCOLUMNW, i, &col as *const _ as _);
        }
        SendMessageW(
            ctl(h, 1),
            EM_SETCUEBANNER,
            1,
            w!("예)  ㄷㅋ   또는   ext:pdf,hwp  -백업") as _,
        );
        SendMessageW(
            ctl(h, 2),
            EM_SETCUEBANNER,
            1,
            w!("폴더를 고른 뒤 범위에 추가하세요") as _,
        );
        for id in [1, 2] {
            SetWindowSubclass(ctl(h, id), Some(on_edit), 1, 0);
        }
        DragAcceptFiles(h, 1);
    }
}

fn layout(h: HWND, big: bool, fonts: &mut [HFONT; 2], renew: bool) {
    layout_at(h, big, fonts, renew, unsafe { GetDpiForWindow(h) } as i32)
}

fn layout_at(h: HWND, big: bool, fonts: &mut [HFONT; 2], renew: bool, dpi: i32) {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let scale = |v: i32| v * dpi / 96;
        let w = r.right * 96 / dpi;
        // 좁은 창은 제목 아래에 도구 단추를 한 줄로 배치한다.
        let header = if w < 1160 { 42 } else { 0 };
        let b = r.bottom * 96 / dpi - header;
        if renew {
            viewer::close();
            let old = *fonts;
            for (i, x) in fonts.iter_mut().enumerate() {
                *x = CreateFontW(
                    -scale(if i == 1 {
                        23
                    } else if big {
                        19
                    } else {
                        15
                    }),
                    0,
                    0,
                    0,
                    if i == 1 { 700 } else { 400 },
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    w!("맑은 고딕"),
                );
            }
            for id in (1..=89).chain(117..=119).chain(131..=168) {
                let a = ctl(h, id);
                if !a.is_null() {
                    SendMessageW(a, WM_SETFONT, fonts[usize::from(id == 6)] as _, 1);
                }
            }
            for f in old {
                if !f.is_null() {
                    DeleteObject(f);
                }
            }
        }
        let place = |id, x, y, dx: i32, dy: i32| {
            let a = ctl(h, id);
            if !a.is_null() {
                ShowWindow(a, if dx > 0 { SW_SHOWNA } else { SW_HIDE });
                MoveWindow(a, scale(x), scale(y), scale(dx.max(1)), scale(dy.max(1)), 1);
            }
        };
        let pos = |id, x, y, dx, dy| place(id, x, y + header, dx, dy);
        if header > 0 {
            place(6, 16, 8, w - 32, 38);
            for (i, id) in [60, 61, 62, 44, 45, 14].into_iter().enumerate() {
                let x = |n| 16 + n * (w - 28) / 6;
                let col = i as i32;
                pos(id, x(col), 8, x(col + 1) - x(col) - 4, 34);
            }
        } else {
            pos(6, 16, 10, w - 766, 38);
            pos(60, w - 748, 8, 104, 34);
            pos(61, w - 640, 8, 104, 34);
            pos(62, w - 532, 8, 124, 34);
            pos(44, w - 404, 8, 118, 34);
            pos(45, w - 282, 8, 138, 34);
            pos(14, w - 136, 8, 120, 34);
        }
        for (i, id) in [27, 28].into_iter().enumerate() {
            let y = 54 + i as i32 * 41;
            pos(id, 16, y + 4, 112, 30);
            pos(i as u16 + 1, 132, y, w - 420, 34);
        }
        pos(22, w - 278, 54, 112, 34);
        pos(23, w - 162, 54, 55, 34);
        pos(24, w - 104, 54, 90, 34);
        pos(3, w - 278, 95, 130, 34);
        pos(4, w - 144, 95, 130, 34);
        let left = if w > 940 { 188 } else { 146 };
        let right = if w > 1120 { 232 } else { 0 };
        pos(29, 14, 178, left - 8, 31);
        pos(30, 14, 212, left - 8, 31);
        pos(25, 16, 145, left - 8, 28);
        pos(8, 14, 248, left - 8, b - 556);
        pos(26, w - right, 145, right - 12, 28);

        let albums = get(h, 63) == "찾기로";
        let drawer = get(h, 119).to_string_lossy().starts_with("서랍 도구");
        let simple = drawer || !albums && get(h, 117) == "파일 도구";
        for id in [134, 135, 139, 140, 146, 147, 149, 151, 162, 164, 168] {
            if !ctl(h, id).is_null() {
                ShowWindow(ctl(h, id), SW_HIDE);
            }
        }
        for id in 117..=119 {
            ShowWindow(ctl(h, id), SW_HIDE);
        }
        for id in 64..=89 {
            ShowWindow(ctl(h, id), SW_HIDE);
        }
        if !simple {
            pos(9, w - right, 176, right - 14, b - 341);
            pos(5, left + 14, 265, w - left - right - 24, b - 429);
        }
        if albums {
            for id in [
                11, 12, 13, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 46, 47, 48, 49, 50,
                51, 53, 54, 55, 56, 57, 58, 59, 20, 21, 10, 52, 60, 61, 62,
            ] {
                ShowWindow(ctl(h, id), SW_HIDE);
            }
            let x = left + 14;
            let room = w - x - right - 12;
            let row = |ids: &[u16], y: i32| {
                let step = room / ids.len() as i32;
                for (i, id) in ids.iter().enumerate() {
                    pos(*id, x + step * i as i32, y, step - 4, 35)
                }
            };
            row(&[10, 83, 84, 85, 78, 79], 140);
            let third = room / 3;
            pos(65, x, 183, third + 24, 280);
            pos(64, x + third + 29, 183, third - 34, 35);
            pos(66, x + third * 2, 183, third / 2 - 3, 35);
            pos(67, x + third * 2 + third / 2, 183, third / 2 - 3, 35);
            row(&[68, 69, 70, 71, 72], 224);
            for (n, group) in [[73, 74, 75, 88, 76, 77, 89], [80, 81, 82, 86, 21, 52, 87]]
                .iter()
                .enumerate()
            {
                let bw = (w - 28) / 7;
                for (i, id) in group.iter().enumerate() {
                    pos(*id, 14 + bw * i as i32, b - 137 + n as i32 * 46, bw - 4, 35)
                }
            }
            if header > 0 {
                for (i, id) in [49, 60, 62].iter().enumerate() {
                    let bw = (w - 28) / 6;
                    pos(*id, 16 + i as i32 * bw, 8, bw - 4, 34)
                }
            } else {
                pos(49, w - 748, 8, 104, 34);
                pos(60, w - 640, 8, 104, 34);
                pos(62, w - 532, 8, 124, 34);
            }
        } else if !simple {
            let mut dx = left + 14;
            for (id, len) in [
                (53, 108),
                (54, 151),
                (55, 80),
                (56, 80),
                (58, 80),
                (59, 80),
                (57, 66),
            ] {
                pos(id, dx, 224, len, 34);
                dx += len + 4;
            }
            let mut dx = left + 14;
            for (id, len) in [(48, 171), (49, 112), (50, 108), (51, 157), (52, 105)] {
                pos(id, dx, 184, len, 34);
                dx += len + 4;
            }
            pos(13, left + 489, 140, 184, 38);
            let bw = (w - 28) / 8;
            for (i, id) in [32, 33, 34, 35, 36, 31, 37, 41].into_iter().enumerate() {
                pos(id, 14 + bw * i as i32, b - 137, bw - 4, 34);
            }

            pos(10, left + 14, 140, 108, 38);
            pos(11, left + 126, 140, 222, 38);
            pos(12, left + 352, 140, 133, 38);

            let span = (w - 28) / 8;
            for (i, id) in [20, 21, 39, 38, 40, 42, 46, 47].into_iter().enumerate() {
                pos(id, 14 + span * i as i32, b - 91, span - 4, 35);
            }
            pos(43, 14 + 4 * bw, b - 158, bw, 21);
        }
        for (i, id) in [15, 16, 17, 18, 19].into_iter().enumerate() {
            pos(id, 14, b - 302 + 33 * i as i32, left - 8, 31);
        }
        if !albums {
            for id in [44, 45] {
                ShowWindow(ctl(h, id), SW_HIDE);
            }
            if header > 0 {
                pos(117, 16 + 3 * (w - 28) / 6, 8, (w - 28) / 3 - 4, 34)
            } else {
                pos(117, w - 404, 8, 256, 34)
            }
        }
        if simple {
            for id in [
                11, 12, 13, 20, 21, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 46, 47, 49,
                50, 51, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62,
            ] {
                ShowWindow(ctl(h, id), SW_HIDE);
            }
            let x = left + 14;
            let avail = w - right - 12 - x;
            pos(10, x, 140, 110, 36);
            pos(48, x + 114, 140, 176, 36);
            pos(118, x + 294, 140, avail - 414, 36);
            pos(52, x + avail - 116, 140, 112, 36);
            pos(5, x, 186, avail, b - 247);
            pos(9, w - right, 176, right - 14, b - 237);
            pos(119, 14, b - 124, left - 8, 68);
            if header > 0 {
                place(6, 16, 8, w - 32, 38);
                pos(44, 16, 8, (w - 28) / 4 - 4, 34);
                pos(45, 16 + (w - 28) / 4, 8, (w - 28) / 4 - 4, 34)
            } else {
                pos(6, 16, 10, w - 688, 38);
                pos(44, w - 668, 8, 124, 34);
                pos(45, w - 540, 8, 132, 34)
            }
        }
        pos(63, 14, 140, left - 8, 34);
        if !simple {
            pos(119, 14, 247, left - 8, 32);
            pos(8, 14, 283, left - 8, b - 590);
        }
        if drawer {
            for id in [
                10, 48, 118, 117, 44, 45, 60, 61, 62, 63, 29, 30, 8, 4, 26, 23, 24, 22, 27, 28,
            ] {
                ShowWindow(ctl(h, id), SW_HIDE);
            }
            place(6, 16, 7, w - 300, 38);
            place(14, w - 260, 8, 116, 34);
            place(162, w - 140, 8, 124, 34);
            place(1, 16, 54, w / 2 - 23, 34);
            place(2, w / 2, 54, w / 2 - 153, 34);
            place(3, w - 147, 54, 131, 34);
            let a = (w - 32) / 6;
            place(164, 16, 96, 2 * a - 6, 300);
            SendMessageW(ctl(h, 164), CB_SETDROPPEDWIDTH, scale(w - 40) as usize, 0);
            place(168, 16 + 2 * a, 96, 2 * a - 6, 34);
            place(134, 16 + 4 * a, 96, a - 5, 34);
            place(135, 16 + 5 * a, 96, a, 34);
            for (i, id) in [119, 139, 140, 146, 147, 149, 151].iter().enumerate() {
                let bw = (w - 28) / 7;
                place(*id, 16 + i as i32 * bw, 138, bw - 4, 36)
            }
            let side = (w / 4).max(240);
            place(5, 16, 182, w - side - 39, b + header - 283);
            place(9, w - side - 16, 182, side, b + header - 283);
            for (i, id) in [15, 16, 17, 18, 52].iter().enumerate() {
                let bw = (w - 28) / 5;
                pos(*id, 16 + i as i32 * bw, b - 91, bw - 4, 35)
            }
            ShowWindow(ctl(h, 19), SW_HIDE);
        }
        pos(25, 16, 0, 0, 0);
        pos(7, 16, b - 48, w - 30, 46);
        let widths = if drawer {
            [258, 85, 180, 135, 450]
        } else {
            [190, 100, 120, 150, 450]
        };
        for (i, x) in widths.into_iter().enumerate() {
            SendMessageW(
                ctl(h, 5),
                LVM_SETCOLUMNWIDTH,
                i,
                scale(if big { x * 5 / 4 } else { x }) as _,
            );
        }
    }
}

struct App {
    drawer: drawer_ui::Panel,
    pinned: Report,
    record: Option<Meta>,
    previous: Option<crate::collections::Baseline>,
    history: crate::collections::History,
    back: Option<albums::Back>,
    restore: Option<albums::Selection>,
    h: HWND,
    j: Jobs,
    v: View,
    big: bool,
    fonts: [HFONT; 2],
    saved: String,
    saved_roots: Roots,
    due: Option<Instant>,
    busy: bool,
    progress: Instant,
}

impl App {
    fn status(&self, s: &str) {
        set(self.h, 7, s)
    }
    fn display(&mut self, p: Arc<Page>) {
        if grid::active() {
            self.j.cancel_tile();
            grid::reset(
                self.h,
                !p.rows.is_empty() && matches!(self.v.mode, 10 | 68 | 84),
            );
        }
        viewer::close();
        crate::music::stop();
        unsafe {
            let n = p.len();
            set(self.h, 9, &p.note);
            PAGE.with_borrow_mut(|old| *old = p);
            let list = ctl(self.h, 5);
            let clear = LVITEMW {
                stateMask: LVIS_SELECTED | LVIS_FOCUSED,
                ..Default::default()
            };
            if SendMessageW(list, LVM_GETSELECTEDCOUNT, 0, 0) != 0
                || SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as _) >= 0
            {
                SendMessageW(list, LVM_SETITEMSTATE, usize::MAX, &clear as *const _ as _);
            }
            SendMessageW(list, LVM_SETITEMCOUNT, n, LVSICF_NOINVALIDATEALL as _);
            InvalidateRect(list, null(), 0);
        }
    }
    fn start(&mut self) {
        self.drawer.cancel();
        self.drawer.review = None;
        self.fold_drawer();
        self.v.photos = Default::default();
        self.v.texts = Default::default();
        self.back = None;
        self.restore = None;
        if self.v.mode >= 48 {
            self.v.mode = 10;
            self.v.text = get(self.h, 1).to_string_lossy().into_owned();
            self.v.content.clear();
        }
        self.v.keep.clear();
        self.v.omit.clear();
        self.v.selected.clear();
        self.display(Arc::default());
        self.busy = true;
        self.j.start(self.v.roots.clone(), self.pinned.clone());
        set(
            self.h,
            8,
            &self
                .v
                .roots
                .iter()
                .map(|(p, r)| format!("[{}]\r\n{}\r\n", r.label(), show(p)))
                .collect::<Vec<_>>()
                .join("\r\n"),
        );
        set(self.h, 16, "일시 정지");
        self.status("폴더 확인 중…");
    }
    fn refresh(&mut self) {
        self.due = None;
        if self.v.roots.is_empty() {
            self.busy = false;
            self.status("먼저 검사할 폴더를 추가하세요.");
            return;
        }
        if !self.j.done && self.v.mode != 10 {
            self.status("범위 검사가 끝나면 계산합니다.");
            return;
        }
        if !matches!(self.v.mode,10..=12 | 68 | 78 | 79 | 83..=85) {
            self.display(Arc::default())
        }
        let label = match self.v.mode {
            99 => "축소 비교".into(),
            95 => "사진 후보".into(),
            120 => "동의어 찾기".into(),
            _ => get(self.h, self.v.mode).to_string_lossy().into_owned(),
        };
        set(self.h, 6, &format!("검색냥   /   {label}"));
        self.busy = true;
        // 파일명만 다시 찾을 때는 직전 결과를 보여 주되 완료 표시는 즉시 거둔다.
        self.status(if self.v.mode == 10 && self.v.content.is_empty() {
            "검색 중…"
        } else {
            "결과 계산 중…"
        });
        self.j.refresh(self.v.clone())
    }
    fn command(&mut self, id: u16, arg: i32) {
        unsafe {
            let h = self.h;
            if matches!(id,4|15|29|30|45|63..=89|111..=119|131..=174|178|200..=327)
                && ctl(h, 64).is_null()
            {
                create_controls(h, Some(self.fonts[0]));
            }
            let p = PAGE.with_borrow(Arc::clone);
            let picked = || {
                selected(h)
                    .first()
                    .and_then(|&i| p.line(i))
                    .and_then(|l| p.file(&l))
            };
            if self.drawer.running()
                && matches!(
                    id,
                    4 | 15 | 19 | 29 | 30 | 39 | 45 | 111..=116 | 127 | 128 | 175 | 176
                )
            {
                self.status("서랍 작업을 마치거나 취소한 뒤 범위와 기록을 바꾸세요.");
                return;
            }
            if matches!(id,1|10..=13|31|48..=50|53|60|61|89|99|115|117) {
                self.fold_drawer();
            }
            match id {
                119|131..=174|178|200..=327=>{
                    if let Err(e)=self.drawer_action(id,&p){self.status(&e)}
                }
                1 => {
                    if matches!(self.v.mode, 49 | 53 | 60 | 61 | 48 | 50 | 95..=110) {
                        self.v.mode = 10;
                        self.v.selected.clear();
                    }
                    self.v.text = get(h, 1).to_string_lossy().into();
                    self.v.content.clear();
                    self.j.filter.cancel();
                    self.j.view_id += 1;
                    if matches!(self.v.mode, 13 | 31 | 42) {
                        self.display(Arc::default())
                    }
                    self.due = Some(if matches!(self.v.mode, 10 | 68 | 78 | 79 | 83..=85) {
                        Instant::now()
                    } else {
                        Instant::now() + std::time::Duration::from_millis(65)
                    });
                }
                3 => {
                    if let Some(s) = choose(h) {
                        SetWindowTextW(ctl(h, 2), wide(s).as_ptr());
                        self.status(if self.drawer.open{"목적지를 확인하고 학생용 또는 일반 준비를 누르세요."}else{"경로를 확인하고 범위에 추가하세요."})
                    }
                }
                4 | 29 | 30 => {
                    let raw = get(h, 2);
                    match local(&PathBuf::from(raw)) {
                        Ok(path) => {
                            let role = match id {
                                29 => Role::Protect,
                                30 => Role::Skip,
                                _ => Role::Target,
                            };
                            if let Some((_, r)) = self.v.roots.iter_mut().find(|(p, _)| *p == path)
                            {
                                *r = (*r).max(role)
                            } else {
                                self.v.roots.push((path, role))
                            }
                            self.start()
                        }
                        Err(e) => self.status(&e.to_string()),
                    }
                }
                10..=13 | 31 => {
                    self.v.text = get(h, 1).to_string_lossy().into();
                    self.v.content.clear();
                    if self.v.mode >= 48 {
                        self.v.selected.clear()
                    }
                    self.v.mode = id;
                    self.v.target = if id == 31 {
                        get(h, 36).to_string_lossy().trim().to_owned()
                    } else {
                        String::new()
                    };
                    self.v.col = -1;
                    set(
                        h,
                        6,
                        &format!("검색냥   /   {}", get(h, id).to_string_lossy()),
                    );
                    if id != 31 {
                        self.v.selected.clear()
                    }
                    self.refresh()
                }
                14 => {
                    self.big = !self.big;
                    set(
                        h,
                        14,
                        if self.big {
                            "기본 글씨"
                        } else {
                            "글씨 크게"
                        },
                    );
                    layout(h, self.big, &mut self.fonts, true)
                }
                15 => self.start(),
                16 => {
                    let was = self.j.scan.pause.fetch_xor(true, Ordering::Relaxed);
                    set(h, 16, if was { "일시 정지" } else { "계속" });
                    self.status(if was {
                        "계속 검사합니다."
                    } else {
                        "일시 정지"
                    })
                }
                17 if self.drawer.running()=>{self.drawer.cancel();self.status("서랍 작업 취소 요청 · 이미 확인된 사본은 유지해요.")},
                17 if self.j.analysing => {
                    self.j.cancel_analysis();
                    self.j.scan.pause.store(false, Ordering::Relaxed);
                    set(h, 16, "일시 정지");
                    self.status("분석을 취소했어요. 목록은 유지합니다.")
                }
                17 => {
                    self.j.stop();
                    self.v.photos=Default::default();self.v.texts=Default::default();
                    self.j.rows = Arc::default();
                    self.j.report = Report::default();
                    self.due = None;
                    self.busy = false;
                    self.display(Arc::default());
                    self.status("취소했습니다. 다시 검사로 시작하세요.")
                }
                18 => {
                    let was = self.j.scan.quiet.fetch_xor(true, Ordering::Relaxed);
                    set(
                        h,
                        18,
                        if was {
                            "조용히 검사"
                        } else {
                            "조용히 검사 ✓"
                        },
                    )
                }
                19 => {
                    self.v.roots.clear();
                    self.pinned=Report::default();self.saved_roots.clear();
                    self.v.destination = None;
                    self.start();
                    set(h, 2, "")
                }
                20 => {
                    if let Some(r) = picked() {
                        copy(h, r.path.clone().into_os_string());
                        self.status("전체 경로를 복사했습니다.")
                    }
                }
                21 => {
                    if let Some(r) = picked()
                        && let Some(folder) = r.path.parent()
                    {
                        let folder = folder.to_owned();
                        std::thread::spawn(move || {
                            if check_dirs(&folder).is_ok() {
                                CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
                                ShellExecuteW(
                                    null_mut(),
                                    w!("open"),
                                    wide(folder).as_ptr(),
                                    null(),
                                    null(),
                                    SW_SHOWNORMAL,
                                );
                                CoUninitialize();
                            }
                        });
                    }
                }
                22 => {
                    let s = get(h, 1).to_string_lossy().into_owned();
                    if s.trim().is_empty() {
                        self.status("찾을 글자를 검색창에 입력하세요.");
                        return;
                    }
                    self.v.mode = 10;
                    self.v.content = s;
                    self.v.text.clear();
                    self.refresh()
                }
                23 => {
                    self.saved = get(h, 1).to_string_lossy().into();
                    self.status("이 창을 닫을 때까지 조건을 기억합니다.")
                }
                24 => set(h, 1, &self.saved),
                32..=34 => {
                    let indices = selected(h);
                    if indices.is_empty() {
                        self.status("목록에서 파일을 먼저 선택하세요.");
                        return;
                    }
                    if id == 34 {
                        self.v.selected.clear()
                    }
                    for i in indices {
                        if let Some(l) = p.line(i)
                            && let Some(r) = p.file(&l)
                        {
                            if id == 34 {
                                self.v.selected.insert(r.path.clone());
                            } else if l.group > 0 && id == 32 {
                                self.v.keep.insert(r.path.clone());
                            } else if l.group > 0 {
                                self.v.omit.insert(r.path.clone());
                            } else {
                                self.status("똑같은 파일 찾기에서 그룹을 선택하세요.");
                                return;
                            }
                        }
                    }
                    if id == 34 && self.v.selected.len() < 2 {
                        self.v.selected.clear();
                        self.status("비교할 파일을 두 개 이상 선택하세요.");
                        return;
                    }
                    self.v.mode = 13;
                    self.v.col = -1;
                    self.refresh()
                }
                35 => {
                    self.v.two = !self.v.two;
                    set(
                        h,
                        35,
                        if self.v.two {
                            "두 볼륨 ✓"
                        } else {
                            "두 볼륨에 보존"
                        },
                    );
                    self.refresh()
                }
                36 if self.v.mode == 31 => self.command(31, 0),
                37 => {
                    MessageBoxW(
                        h,
                        w!(
                            "크기와 SHA-256을 확인하고 주 데이터를 처음부터 끝까지 대조합니다.\n추가 스트림, 권한, 시간, 위치, 소유권과 보존 가치는 일치 판정에 포함되지 않습니다.\n일치본 미발견은 현재 검사한 범위에만 해당합니다.\n\n문서 비교는 본문과 표 경계를 따로 대조하며 정리 대상을 만들지 않습니다.\n본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다."
                        ),
                        w!("왜 같은 파일인가요?"),
                        MB_OK,
                    );
                }
                38 => {
                    let mut csv = String::from("번호,크기_바이트,그룹,판정\r\n");
                    for i in 0..p.len() {
                        let Some(l) = p.line(i) else { continue };
                        let k = p.cell(i, 2);
                        let safe: String = k
                            .chars()
                            .filter(|x| x.is_alphanumeric() || *x == ' ')
                            .collect();
                        csv += &format!("{},{},{},{}\r\n", i + 1, l.size, l.group, safe)
                    }
                    copy(h, csv.into());
                    self.status("경로와 이름을 가린 CSV를 복사했습니다.")
                }
                39 => {
                    if let Some(r) = picked()
                        && let Some(dir) = r.path.parent()
                    {
                        if !self.v.roots.contains(&(dir.into(), Role::Protect)) {
                            self.v.roots.push((dir.into(), Role::Protect))
                        }
                        self.start()
                    }
                }
                40 => {
                    MessageBoxW(
                        h,
                        w!(
                            "실제 파일 이동이 잠겨 있습니다. 이 프리뷰에서 실행한 작업과 복원할 파일은 없습니다.\n시험용 보관함과 저널은 프리뷰에서 열 수 없습니다."
                        ),
                        w!("작업 내역과 복원"),
                        MB_OK,
                    );
                }
                41 => {
                    self.v.omit.clear();
                    self.v.keep.clear();
                    self.v.selected.clear();
                    self.v.two = false;
                    self.v.target.clear();
                    set(h, 36, "");
                    set(h, 35, "두 볼륨에 보존");
                    self.refresh()
                }
                42 => {
                    self.v.mode = 42;
                    self.v.col = 1;
                    self.v.desc = true;
                    self.refresh()
                }
                44 => {
                    self.saved_roots = self.v.roots.clone();
                    self.status("이 창을 닫을 때까지 현재 범위를 기억합니다.")
                }
                45 => {
                    self.v.roots = self.saved_roots.clone();
                    self.start()
                }
                54 => {
                    if !cfg!(feature = "fingerprint") {
                        self.status("음향 지문을 제외한 빌드입니다.");
                        return;
                    }
                    self.v.acoustic = !self.v.acoustic;
                    set(
                        h,
                        54,
                        if self.v.acoustic {
                            "음향 지문 켜짐"
                        } else {
                            "음향 지문 꺼짐"
                        },
                    );
                    if matches!(self.v.mode, 53 | 61) {
                        self.refresh()
                    }
                }
                57 => {
                    if crate::music::stop() {
                        self.status("재생 중지")
                    }
                }
                55 | 56 | 58 | 59 => self.status(crate::music::play(&p, id)),
                62 => {
                    if p.gallery.is_some() {
                        viewer::open(h, self.fonts[0])
                    } else {
                        self.status("그림 비교나 영상 비교를 먼저 하세요.")
                    }
                }
                124|125=>{
                    if !crate::converter::enabled(){self.command(123,0);return}
                    if self.busy||self.j.analysing||!self.j.done||!Arc::ptr_eq(&self.j.rows,&p.rows)||selected(h).len()!=1{return}
                    let Some(file)=picked()else{return};
                    let Some(parent)=choose(h)else{return};
                    let mut v=self.v.clone();
                    v.selected.clear();v.selected.insert(file.path.clone());v.mode=id;
                    v.engine=PathBuf::from(get(h,2));v.output=PathBuf::from(parent);
                    let action=if id==125{
                        let Some(page)=get(h,64).to_string_lossy().parse::<u16>().ok().filter(|n|*n>0)else{self.status("모음 이름 칸에 OCR을 요청할 한 쪽의 번호를 적으세요.");return};
                        v.ocr_page=Some(page);
                        format!("{page}쪽 OCR 후보 · 텍스트 파일 저장")
                    }else{"긴 변 2048 JPEG · 화질 손실 · 위치 제거 미확인".into()};
                    let message=format!("{action}\r\n원본 {}\r\n결과 {} 아래 새 폴더\r\n원본은 유지하며 새 사본을 만들까요?",show(&file.path),show(&v.output));
                    if MessageBoxW(h,wide(message).as_ptr(),w!("새 사본 확인"),MB_OKCANCEL|MB_DEFBUTTON2)==IDOK{self.j.analyse(v)}
                }
                95..=98 => {
                    if !self.j.done
                        || self.busy
                        || self.j.analysing
                        || p.len() == 0
                        || !Arc::ptr_eq(&self.j.rows, &p.rows)
                    {
                        self.status("목록을 확인하고 진행 중인 분석을 마치거나 취소하세요.");
                        return;
                    }
                    let mut v = self.v.clone();
                    v.mode = id;
                    v.text.clear();
                    v.content.clear();
                    v.col = -1;
                    v.selected.clear();
                    let mut items = selected(h);
                    if id == 97 && items.len() != 1 {
                        self.status("HTML 또는 Markdown 교재 한 개를 선택하세요.");
                        return;
                    }
                    if items.is_empty() {
                        items.extend(0..p.len())
                    }
                    for i in items {
                        if let Some(l) = p.line(i)
                            && let Some(r) = p.file(&l)
                        {
                            v.selected.insert(r.path.clone());
                        }
                    }
                    if v.selected.is_empty() {
                        self.status("현재 폴더에서 확인한 파일이 필요해요.");
                        return;
                    }
                    self.remember(&p);
                    self.j.analyse(v);
                    self.status("현재 목록 분석 중 · 검색을 계속할 수 있어요.");
                }
                100 => {
                    if let Some(result) = self.j.recent.clone() {
                        self.j.filter.cancel();
                        self.j.view_id += 1;
                        self.busy = false;
                        self.due = None;
                        self.status(&result.summary);
                        self.display(result)
                    } else {
                        self.status("최근 분석 결과가 없어요.")
                    }
                }
                120=>{self.remember(&p);self.open_list(120)}
                121=>{
                let input=get(h,64);
                match Arc::make_mut(&mut self.v.dictionary).replace(&input.to_string_lossy()){
                Ok(())=>{set(h,64,"");self.status("이번 창에서 사용할 동의어를 바꿨어요.")},
                Err(e)=>self.status(&e)}
                }
                122=>{
                let Some(page)=self.j.recent.as_ref().filter(|p|p.items.first().is_some_and(|l|l.kind=="교재"))else{self.status("먼저 교재 연결을 점검하세요.");return};
                let keys=page.items.iter().filter_map(|l|page.file(l)).map(crate::collections::Key::from).collect();
                let scope=crate::collections::Scope::new(&self.v.roots,&self.j.report);
                match self.history.apply(&mut self.v.book,|b|b.mark(&scope,keys,69)){
                Ok(())=>self.open_list(68),Err(e)=>self.status(&e)
                }
                }
                123=>self.status("변환냥 미승인 · 변환과 OCR은 꺼져 있어요. 일반 사본의 GPS·개인정보는 제거되지 않아요."),
                126=>{
                    if !self.j.done||self.busy{return}
                    self.j.cancel_tile();grid::reset(h,!grid::active());
                    InvalidateRect(ctl(h,5),null(),1);
                    self.status(if grid::active(){"사진 격자 · 보이는 JPEG와 PNG만 읽어요. 선택 작업에서 목록으로 돌아가세요."}else{"목록으로 돌아왔어요."})
                }
                130=>grid::request(h,&mut self.j),
                117 => {
                    set(
                        h,
                        117,
                        if get(h, 117) == "파일 도구" {
                            "간단히 보기"
                        } else {
                            "파일 도구"
                        },
                    );
                    layout(h, self.big, &mut self.fonts, false)
                }
                118 => {
                    if let Err(e) = self.collection(87, &p) {
                        self.status(&e)
                    }
                }
                63..=89 | 111..=116 |127..=129 |175..=177 => {
                    if let Err(e) = self.collection(id, &p) {
                        self.status(&e)
                    }
                }
                48..=50 | 53 | 60 | 61 | 99 => {
                    if self.j.analysing {
                        self.j.cancel_analysis()
                    }
                    self.remember(&p);
                    self.v.selected.clear();
                    if matches!(id, 49 | 53 | 60 | 61 | 99) {
                        let mut indices = selected(h);
                        if indices.is_empty() && p.len() == 2 {
                            indices.extend([0, 1]);
                        }
                        for index in indices {
                            if let Some(l) = p.line(index)
                                && let Some(r) = p.file(&l)
                            {
                                self.v.selected.insert(r.path.clone());
                            }
                        }
                        if self.v.selected.len() != 2 {
                            self.status(if id >= 60 {
                                "목록에서 비교할 두 파일을 Ctrl로 선택하세요."
                            } else if id == 53 {
                                "목록에서 MP3 두 개를 Ctrl로 선택하세요."
                            } else {
                                "목록에서 문서 두 개를 Ctrl로 선택하세요."
                            });
                            return;
                        }
                    }
                    self.v.content = get(h, 1).to_string_lossy().into_owned();
                    self.v.text.clear();
                    self.v.mode = id;
                    self.v.col = -1;
                    self.refresh()
                }
                51 => {
                    self.v.relax = !self.v.relax;
                    set(
                        h,
                        51,
                        if self.v.relax {
                            "공백 완화 켜짐"
                        } else {
                            "공백 완화 꺼짐"
                        },
                    );
                    if self.v.mode == 49 {
                        self.refresh()
                    }
                }
                52 => {
                    let detail = selected(h)
                        .first()
                        .map(|&i| p.detail(i))
                        .unwrap_or_else(|| p.note.clone());
                    MessageBoxW(
                        h,
                        wide(detail.chars().take(850).collect::<String>()).as_ptr(),
                        w!("상세 정보"),
                        MB_OK,
                    );
                }
                46 => {
                    if let Some(raw) = choose(h) {
                        match local(&PathBuf::from(raw)) {
                            Ok(dst) => {
                                self.v.destination = Some(dst);
                                self.command(31, 0)
                            }
                            Err(e) => self.status(&e.to_string()),
                        }
                    }
                }
                47 => {
                    self.v.destination = None;
                    self.command(31, 0)
                }
                90 | 91 => layout(h, self.big, &mut self.fonts, id == 91),
                92 => self.status("끌어온 폴더를 확인하고 범위 추가를 누르세요."),
                93 if self.drawer.open=>self.status("서랍 도구의 위·아래로 순서를 바꿀 수 있어요."),
                93 if self.j.recent.as_ref().is_some_and(|a| Arc::ptr_eq(&p, a)) => {
                    self.status("비교한 두 행을 함께 보기 위해 분석 결과는 쌍 순서로 표시해요.")
                }
                93 => {
                    self.restore = Some(albums::selection(h, &p));
                    self.v.desc = self.v.col == arg && !self.v.desc;
                    self.v.col = arg;
                    self.refresh()
                }
                94 => {
                    if let Some(&i) = selected(h).first() {
                        set(h, 9, &p.detail(i))
                    } else {
                        set(h, 9, &p.note)
                    }
                }
                _ => (),
            }
        }
    }
    fn pump(&mut self) {
        self.j.reap();
        let q = QUEUE.with_borrow_mut(std::mem::take);
        for (id, n) in q {
            self.command(id, n)
        }
        if self.due.is_some_and(|d| Instant::now() >= d) {
            self.refresh()
        }
        let progress = self.progress.elapsed().as_millis() >= 100;
        if progress {
            self.progress = Instant::now();
        }
        if progress
            && self.busy
            && self.j.filter.bytes.load(Ordering::Relaxed) > 0
            && self.j.done
            && !self.j.scan.pause.load(Ordering::Relaxed)
        {
            self.status(&format!(
                "검사 중 · 발견 {}개 · {} 읽음 · {}",
                self.j.rows.len(),
                unit(self.j.filter.bytes.load(Ordering::Relaxed)),
                self.j.report.summary()
            ));
        }
        if progress
            && self
                .drawer
                .feedback
                .is_none_or(|t| t.elapsed().as_millis() > 1200)
            && self.j.analysing
            && !self.busy
            && !self.j.scan.pause.load(Ordering::Relaxed)
        {
            self.status(&format!(
                "분석 중 · {} 읽음 · 검색 결과 {}개 · 취소하면 목록을 유지해요.",
                unit(self.j.analysis.bytes.load(Ordering::Relaxed)),
                PAGE.with_borrow(|p| p.len())
            ));
        }
        self.drawer_pump(progress);
        while let Ok((id, event)) = self.j.rx.try_recv() {
            match event {
                Event::Analysis(view, mode, result) if id == self.j.analysis_id => {
                    self.j.analysing = false;
                    match result {
                        Ok(page) => {
                            if mode == 95 {
                                self.v.photos = page.photos.clone();
                            }
                            if mode == 96 {
                                self.v.texts = page.texts.clone();
                            }
                            self.j.recent = Some(page.clone());
                            if view == self.j.view_id && self.due.is_none() {
                                self.status(&page.summary);
                                self.display(page)
                            } else {
                                self.status(
                                    "분석 완료 · 도구 더보기에서 최근 분석 결과를 확인하세요.",
                                )
                            }
                        }
                        Err(e) => self.status(&e),
                    }
                }
                Event::Tile(i, b) if id == self.j.tile_id => {
                    grid::ready(self.h, i, b);
                    grid::request(self.h, &mut self.j)
                }
                Event::Progress(n, s) if id == self.j.id => {
                    self.status(&format!("발견 {n}개 · {s}"))
                }
                Event::Offline if id == self.j.id => {
                    self.j.stop();
                    self.busy = false;
                    self.due = None;
                    self.display(Arc::default());
                    self.status("폴더가 연결되지 않았거나 다른 위치예요. 다시 연결 후 다시 검사하거나 범위를 비우고 직접 고르세요.");
                }
                Event::Ready(rows, rep, done) if id == self.j.id => {
                    if done {
                        self.pinned.ids = rep.ids.clone();
                    }
                    self.j.rows = rows;
                    self.j.report = rep;
                    self.j.done = done;
                    if done && self.drawer.compare_loaded {
                        self.drawer.compare_loaded = false;
                        self.busy = false;
                        self.command(155, 0);
                        continue;
                    }
                    if done || self.v.mode == 10 && self.v.content.is_empty() {
                        self.refresh()
                    }
                }
                Event::Page(result) if id == self.j.view_id => {
                    self.busy = false;
                    match result {
                        Ok(p) => {
                            self.status(&format!(
                                "{} · {}개 발견 · {} 읽음 · {}",
                                if self.j.done { "완료" } else { "검사 중" },
                                self.j.rows.len(),
                                unit(self.j.filter.bytes.load(Ordering::Relaxed)),
                                p.summary
                            ));
                            self.display(p.clone());
                            if let Some(s) = self.restore.take() {
                                s.apply(self.h, &p)
                            }
                        }
                        Err(e) => {
                            self.display(Arc::default());
                            self.status(&e)
                        }
                    }
                }
                Event::Changed if id == self.j.id => {
                    self.start();
                    self.status("변경 감지 · 범위를 다시 확인합니다.")
                }
                _ => (),
            }
        }
    }
}

pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as _,
            dwICC: ICC_LISTVIEW_CLASSES,
        });
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            hInstance: instance,
            lpszClassName: w!("HackNyangFinder"),
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as _,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            0,
            wc.lpszClassName,
            wide(format!(
                "검색냥 08 시험판  ·  파일 찾기와 작업 서랍   {}",
                env!("CARGO_PKG_VERSION")
            ))
            .as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1188 * GetDpiForSystem() as i32 / 96,
            696 * GetDpiForSystem() as i32 / 96,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        controls(h);
        let mut app = App {
            drawer: Default::default(),
            record: None,
            pinned: Report::default(),
            previous: None,
            history: Default::default(),
            back: None,
            restore: None,
            h,
            j: Jobs::default(),
            v: View {
                mode: 10,
                col: -1,
                ..Default::default()
            },
            big: false,
            fonts: [null_mut(); 2],
            saved: String::new(),
            saved_roots: vec![],
            due: None,
            busy: false,
            progress: Instant::now(),
        };
        app.j.window = h as usize;
        layout(h, false, &mut app.fonts, true);
        let mut ready = RECT::default();
        GetClientRect(h, &mut ready);
        ShowWindow(h, SW_SHOW);
        SetFocus(ctl(h, 1));
        let mut shown = RECT::default();
        GetClientRect(h, &mut shown);
        if ready.right == shown.right && ready.bottom == shown.bottom {
            QUEUE.with_borrow_mut(|q| q.retain(|(id, _)| *id != 90));
        }
        let mut ticking = false;
        let mut msg = MSG::default();
        loop {
            if IsWindow(h) != 0 {
                app.pump();
                // 입력 대기와 진행량 표시 외에는 작업 스레드가 결과 도착을 알린다.
                let needed = app.j.waiting()
                    || app.drawer.running()
                    || app.due.is_some()
                    || ((app.busy || app.j.analysing)
                        && app.j.done
                        && !app.j.scan.pause.load(Ordering::Relaxed));
                if needed && !ticking {
                    ticking = SetTimer(h, 1, 32, None) != 0;
                } else if !needed && ticking {
                    KillTimer(h, 1);
                    ticking = false;
                }
            }
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                break;
            }
            if viewer::belongs(msg.hwnd) {
                if msg.message == WM_KEYDOWN && msg.wParam == 27 {
                    viewer::close();
                    continue;
                }
            } else if msg.message == WM_SYSKEYDOWN
                && msg.wParam == VK_LEFT as usize
                && !composing(msg.hwnd)
            {
                app.command(89, 0);
                continue;
            } else if msg.message == WM_KEYDOWN && !composing(msg.hwnd) {
                let ctrl = GetKeyState(VK_CONTROL as _) < 0;
                match msg.wParam {
                    73 if ctrl => {
                        app.command(
                            if GetKeyState(VK_SHIFT as _) < 0 {
                                177
                            } else {
                                175
                            },
                            0,
                        );
                        continue;
                    }
                    68 if ctrl => {
                        app.command(
                            if GetKeyState(VK_SHIFT as _) < 0 {
                                if app.drawer.open { 162 } else { 131 }
                            } else {
                                132
                            },
                            0,
                        );
                        continue;
                    }
                    70 if ctrl => {
                        SetFocus(ctl(h, 1));
                        continue;
                    }
                    67 if ctrl && GetKeyState(VK_SHIFT as _) < 0 => {
                        app.command(20, 0);
                        continue;
                    }
                    27 => {
                        app.command(17, 0);
                        continue;
                    }
                    13 => {
                        if GetFocus() == ctl(h, 168) {
                            app.command(134, 0)
                        } else if GetFocus() == ctl(h, 64) {
                            app.command(66, 0)
                        } else if GetFocus() == ctl(h, 1) {
                            app.command(if app.v.mode == 48 { 48 } else { 10 }, 0)
                        } else {
                            SendMessageW(GetFocus(), BM_CLICK, 0, 0);
                        }
                        continue;
                    }
                    9 if IsDialogMessageW(h, &msg) != 0 => continue,
                    _ => (),
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        crate::music::stop();
        app.drawer.cancel();
        app.j.close();
        for f in app.fonts {
            DeleteObject(f);
        }
    }
}
#[cfg(test)]
#[test]
fn p03_dpi_layout() {
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as _,
            dwICC: ICC_LISTVIEW_CLASSES,
        });
        let mut fonts = [null_mut(); 2];
        for dpi in [96, 120, 144, 168, 192, 240] {
            for logical in [870, 873, 1061, 1120, 1121, 1159, 1160, 1224] {
                let width = logical * dpi / 96;
                let height = 730 * dpi / 96;
                let h = CreateWindowExW(
                    0,
                    w!("STATIC"),
                    w!("배율 시험"),
                    WS_POPUP,
                    0,
                    0,
                    width,
                    height,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                assert!(!h.is_null());
                controls(h);
                set(h, 117, "간단히 보기");
                for big in [false, true] {
                    layout_at(h, big, &mut fonts, true, dpi);
                    // 컨트롤끼리 겹치지 않아도 제목이 줄바꿈되어 잘릴 수 있다.
                    let title = ctl(h, 6);
                    let mut area = RECT::default();
                    GetClientRect(title, &mut area);
                    let dc = GetDC(title);
                    let old = SelectObject(dc, fonts[1]);
                    for mode in [10, 11, 12, 13, 31, 42, 48, 49, 50, 53, 60, 61] {
                        let text = wide(format!("검색냥   /   {}", get(h, mode).to_string_lossy()));
                        let mut size = SIZE::default();
                        assert_ne!(
                            GetTextExtentPoint32W(
                                dc,
                                text.as_ptr(),
                                text.len() as i32 - 1,
                                &mut size
                            ),
                            0
                        );
                        assert!(
                            size.cx <= area.right && size.cy <= area.bottom,
                            "mode {mode} @ {dpi} width {logical}: {}x{} > {}x{}",
                            size.cx,
                            size.cy,
                            area.right,
                            area.bottom
                        );
                    }
                    SelectObject(dc, old);
                    ReleaseDC(title, dc);
                    let mut rects = vec![];
                    for id in (1..=89).chain(117..=119).chain(131..=168) {
                        let a = ctl(h, id);
                        if a.is_null() || GetWindowLongW(a, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
                            continue;
                        }
                        let mut r = RECT::default();
                        GetWindowRect(a, &mut r);
                        assert!(
                            r.left >= 0 && r.right <= width && r.top >= 0 && r.bottom <= height,
                            "{id} @ {dpi}"
                        );
                        for (n, prev) in &rects {
                            let mut overlap = RECT::default();
                            assert_eq!(
                                IntersectRect(&mut overlap, prev, &r),
                                0,
                                "{id} overlaps {n} @ {dpi}"
                            );
                        }
                        rects.push((id, r));
                    }
                    assert!(rects.len() >= 40);
                    println!(
                        "모의 {}% 너비={logical} 큰글씨={big} 컨트롤 {}개",
                        dpi * 100 / 96,
                        rects.len()
                    );
                }
                DestroyWindow(h);
            }
        }
        for f in fonts {
            DeleteObject(f);
        }
    }
}

#[test]
fn f32_home_and_albums() {
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as _,
            dwICC: ICC_LISTVIEW_CLASSES,
        });
        let mut fonts = [null_mut(); 2];
        for dpi in [96, 120, 144, 168, 192, 240] {
            for (x, y) in [(870, 630), (1121, 730), (1366, 768), (1920, 1080)] {
                let (width, height) = (x * dpi / 96, y * dpi / 96);
                let h = CreateWindowExW(
                    0,
                    w!("STATIC"),
                    w!("모음 배치"),
                    WS_POPUP,
                    0,
                    0,
                    width,
                    height,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                assert!(!h.is_null());
                controls(h);
                for title in ["모아 보기", "찾기로", "서랍 도구 ▾"] {
                    if title.starts_with("서랍") {
                        set(h, 119, title);
                        set(h, 63, "모아 보기");
                    } else {
                        set(h, 119, "작업 서랍 ▾");
                        set(h, 63, title);
                    }
                    for big in [false, true] {
                        layout_at(h, big, &mut fonts, true, dpi);
                        let mut all = vec![];
                        for id in (1..=89).chain(117..=119).chain(131..=168) {
                            let a = ctl(h, id);
                            if a.is_null() || GetWindowLongW(a, GWL_STYLE) as u32 & WS_VISIBLE == 0
                            {
                                continue;
                            }
                            let mut r = RECT::default();
                            GetWindowRect(a, &mut r);
                            assert!(
                                r.left >= 0 && r.top >= 0 && r.right <= width && r.bottom <= height,
                                "{title} {id} {dpi} {x}"
                            );
                            for (n, prev) in &all {
                                assert_eq!(
                                    IntersectRect(&mut RECT::default(), prev, &r),
                                    0,
                                    "{title} {id} {n} {dpi} {x}"
                                )
                            }
                            all.push((id, r))
                        }
                        assert!(all.iter().any(|(id, _)| *id == 5));
                        assert!(
                            all.iter()
                                .any(|(id, _)| *id
                                    == if title.starts_with("서랍") { 149 } else { 63 })
                        );
                    }
                }
                DestroyWindow(h);
            }
        }
        for f in fonts {
            DeleteObject(f);
        }
    }
}

#[test]
fn ime_private_window() {
    use windows_sys::Win32::UI::Input::Ime::*;
    unsafe {
        let h = CreateWindowExW(
            0,
            w!("STATIC"),
            w!("한글 조합 점검"),
            WS_POPUP,
            0,
            0,
            900,
            680,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!h.is_null());
        controls(h);
        for id in [1, 2, 64, 168] {
            let edit = ctl(h, id);
            SendMessageW(edit, WM_IME_STARTCOMPOSITION, 0, 0);
            assert!(composing(edit));
            SendMessageW(edit, WM_IME_ENDCOMPOSITION, 0, 0);
            assert!(!composing(edit));
        }
        let edit = ctl(h, 168);
        let ctx = ImmCreateContext();
        if !ctx.is_null() {
            let previous = ImmAssociateContext(edit, ctx);
            let s = wide("한");
            let real = ImmIsIME(GetKeyboardLayout(0)) != 0
                && ImmSetCompositionStringW(ctx, SCS_SETSTR, s.as_ptr().cast(), 2, null(), 0) != 0
                && ImmGetCompositionStringW(ctx, GCS_COMPSTR, null_mut(), 0) > 0;
            if real {
                assert!(composing(edit));
            }
            println!("격리 조합 문자열을 실제 입력기가 수락함 {real}");
            ImmAssociateContext(edit, previous);
            ImmDestroyContext(ctx);
        } else {
            println!("격리 입력 문맥 생성 불가");
        }
        DestroyWindow(h);
    }
}
