//! 두 그림의 같은 위치를 함께 확대한다. 원본 경로를 표시하지 않는다.
use super::*;
use crate::visual::Frame;
use std::cell::Cell;
#[derive(Clone, Copy)]
struct State {
    h: HWND,
    zoom: i32,
    x: f64,
    y: f64,
    diff: bool,
    frame: usize,
}
impl State {
    const NEW: Self = Self {
        h: null_mut(),
        zoom: 1,
        x: 0.5,
        y: 0.5,
        diff: false,
        frame: 0,
    };
}
thread_local! {static STATE:Cell<State>=const{Cell::new(State::NEW)};}
pub fn close() {
    let h = STATE.get().h;
    if !h.is_null() {
        unsafe {
            DestroyWindow(h);
        }
    }
}
pub fn belongs(h: HWND) -> bool {
    let v = STATE.get().h;
    !v.is_null() && (h == v || unsafe { IsChild(v, h) != 0 })
}
fn panels(h: HWND) -> (i32, i32, i32) {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let u = GetDpiForWindow(h) as i32;
        (r.right, r.bottom, u.max(96))
    }
}
fn position(f: &Frame, s: State, h: HWND, right: bool) -> [i32; 4] {
    let (w, b, u) = panels(h);
    let pad = 14 * u / 96;
    let width = (w / 2 - 2 * pad).max(1);
    let height = (b - 196 * u / 96).max(1);
    let scale = (width as f64 / f.w as f64).min(height as f64 / f.h as f64) * s.zoom as f64;
    let dw = ((f.w as f64 * scale).round() as i32).max(1);
    let dh = ((f.h as f64 * scale).round() as i32).max(1);
    let origin = |extent: i32, length: i32, focus: f64| {
        if length <= extent {
            (extent - length) / 2
        } else {
            (extent / 2 - (focus * length as f64) as i32).clamp(extent - length, 0)
        }
    };
    [
        pad + if right { w / 2 } else { 0 } + origin(width, dw, s.x),
        119 * u / 96 + origin(height, dh, s.y),
        dw,
        dh,
    ]
}
fn draw(h: HWND, dc: HDC) {
    let (w, b, u) = panels(h);
    let s = STATE.get();
    PAGE.with_borrow(|p|{
 let Some(g)=&p.gallery else{return};
 let Some(pair)=g.pairs.get(s.frame)else{return};
 unsafe{
 let font=CreateFontW(-16*u/96,0,0,0,500,0,0,0,1,0,0,5,0,w!("맑은 고딕"));
 let old=SelectObject(dc,font);SetBkMode(dc,TRANSPARENT as _);
 let pad=14*u/96;
 let label=|x,y,text:&str|{
 let data=wide(text);
 TextOutW(dc,x,y*u/96,data.as_ptr(),(data.len()-1)as _);
 };
 SetTextColor(dc,0x513118);
 label(pad,56,&format!("{}    ·    {}배    ·    {}/{}    ·    그림을 누르면 그 위치를 함께 확대합니다.",g.title,s.zoom,s.frame+1,g.pairs.len()));
 label(pad,91,"A    처음 그림");
 label(w/2+pad,91,if s.diff{"차이    빨강과 주황은 다른 픽셀"}else{"B    비교 그림"});
 for (right,f) in [(false,&pair.a),(true,if s.diff{&pair.heat}else{&pair.b})]{
 let [x,y,dw,dh]=position(f,s,h,right);
 let offset=if right{w/2}else{0};
 let save=SaveDC(dc);
 IntersectClipRect(dc,offset+pad,119*u/96,offset+w/2-pad,b-77*u/96);
 let info=BITMAPINFO{bmiHeader:BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>()as _,biWidth:f.w as _,biHeight:-(f.h as i32),biPlanes:1,biBitCount:32,biCompression:BI_RGB,..Default::default()},..Default::default()};
 SetStretchBltMode(dc,COLORONCOLOR);
 StretchDIBits(dc,x,y,dw,dh,0,0,f.w as _,f.h as _,f.p.as_ptr().cast(),&info,DIB_RGB_COLORS,SRCCOPY);
 RestoreDC(dc,save);
 }
 let mut bounds=RECT{left:pad,top:b-63*u/96,right:w-pad,bottom:b};
 DrawTextW(dc,wide(&pair.caption).as_mut_ptr(),-1,&mut bounds,DT_WORDBREAK|DT_NOPREFIX);
 SelectObject(dc,old);DeleteObject(font);
 }
 })
}
unsafe extern "system" fn viewer(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        let mut s = STATE.get();
        match msg {
            WM_DESTROY => {
                STATE.set(State::NEW);
                return 0;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                draw(h, dc);
                EndPaint(h, &ps);
                return 0;
            }
            WM_PRINTCLIENT => {
                draw(h, w as _);
                return 0;
            }
            WM_GETMINMAXINFO => {
                let u = GetDpiForWindow(h) as i32;
                (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: 810 * u / 96,
                    y: 425 * u / 96,
                };
                return 0;
            }
            WM_DPICHANGED => {
                let r = &*(l as *const RECT);
                MoveWindow(h, r.left, r.top, r.right - r.left, r.bottom - r.top, 1);
                return 0;
            }
            WM_SIZE => {
                buttons(h);
                InvalidateRect(h, null(), 1);
                return 0;
            }
            WM_COMMAND => match w as u16 {
                1 => s.zoom = (s.zoom * 2).min(16),
                2 => s.zoom = (s.zoom / 2).max(1),
                3 => {
                    s.zoom = 1;
                    s.x = 0.5;
                    s.y = 0.5
                }
                4 => s.diff = !s.diff,
                5 => s.frame = s.frame.saturating_sub(1),
                6 => PAGE.with_borrow(|p| {
                    if let Some(g) = &p.gallery {
                        s.frame = (s.frame + 1).min(g.pairs.len() - 1)
                    }
                }),
                7 => {
                    close();
                    return 0;
                }
                _ => return 0,
            },
            WM_LBUTTONDOWN => {
                let x = l as i16 as i32;
                let y = (l >> 16) as i16 as i32;
                PAGE.with_borrow(|p| {
                    let Some(pair) = p.gallery.as_ref().and_then(|g| g.pairs.get(s.frame)) else {
                        return;
                    };
                    let right = x >= panels(h).0 / 2;
                    let f = if right {
                        if s.diff { &pair.heat } else { &pair.b }
                    } else {
                        &pair.a
                    };
                    let [left, top, dw, dh] = position(f, s, h, right);
                    if (left..left + dw).contains(&x) && (top..top + dh).contains(&y) {
                        s.x = (x - left) as f64 / dw as f64;
                        s.y = (y - top) as f64 / dh as f64;
                        s.zoom = (s.zoom * 2).min(16);
                    }
                })
            }
            _ => return DefWindowProcW(h, msg, w, l),
        }
        STATE.set(s);
        set(h, 4, if s.diff { "B 보기" } else { "차이 강조" });
        InvalidateRect(h, null(), 1);
        0
    }
}
fn buttons(h: HWND) {
    let (_, _, u) = panels(h);
    let mut x = 14;
    for (id, width) in [84, 84, 106, 124, 126, 126, 84].into_iter().enumerate() {
        unsafe {
            MoveWindow(
                ctl(h, id as u16 + 1),
                x * u / 96,
                10 * u / 96,
                (width - 5) * u / 96,
                34 * u / 96,
                1,
            );
        }
        x += width;
    }
}
pub fn open(owner: HWND, font: HFONT) {
    close();
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(viewer),
            lpszClassName: w!("FinderCompare"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        };
        RegisterClassW(&class);
        let u = GetDpiForWindow(owner) as i32;
        let h = CreateWindowExW(
            0,
            class.lpszClassName,
            w!("검색냥   /   나란히 보기"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1152 * u / 96,
            570 * u / 96,
            owner,
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        STATE.set(State { h, ..State::NEW });
        for (i, label) in [
            "확대",
            "축소",
            "맞추기",
            "차이 강조",
            "이전 장면",
            "다음 장면",
            "닫기",
        ]
        .iter()
        .enumerate()
        {
            let b = CreateWindowExW(
                0,
                w!("BUTTON"),
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                0,
                0,
                1,
                1,
                h,
                (i + 1) as _,
                instance,
                null(),
            );
            SendMessageW(b, WM_SETFONT, font as _, 1);
            if matches!(i, 4 | 5)
                && PAGE.with_borrow(|p| p.gallery.as_ref().is_none_or(|g| g.pairs.len() == 1))
            {
                ShowWindow(b, SW_HIDE);
            }
        }
        buttons(h);
        ShowWindow(h, SW_SHOW);
    }
}
