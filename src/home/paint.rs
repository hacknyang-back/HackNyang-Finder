//! 색, 글자, 작은 그림. 좌표는 모두 96 DPI 기준이며 실제 크기는 배율이 정한다.
use crate::{list::Kind, scan::wide};
use std::ops::Range;
use windows_sys::{
    Win32::{
        Graphics::Gdi::*,
        System::Registry::*,
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::w,
};

unsafe extern "C" {
    fn fd_begin(dc: HDC, x: i32, y: i32, w: i32, h: i32, scale: f32, back: u32) -> i32;
    fn fd_end();
    fn fd_box(x: f32, y: f32, w: f32, h: f32, r: f32, fill: u32, line: u32, width: f32);
    fn fd_line(a: f32, b: f32, c: f32, d: f32, paint: u32, width: f32);
    fn fd_ring(x: f32, y: f32, r: f32, fill: u32, line: u32, width: f32);
    fn fd_shape(p: *const f32, n: u32, fill: u32, line: u32, width: f32);
    fn fd_text(
        s: *const u16,
        n: u32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        weight: i32,
        paint: u32,
        mode: u32,
        marks: *const u32,
        pairs: u32,
        tint: u32,
        under: u32,
    ) -> f32;
    fn fd_pixels(id: i32, bits: *const u8, w: u32, h: u32) -> i32;
    fn fd_load(id: i32, data: *const u8, size: u32) -> i32;
    fn fd_picture(id: i32, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn fd_forget(id: i32);
    fn fd_close();
}

pub const CAT: i32 = 1;
pub const THUMB: i32 = 2;
pub fn load_cat() {
    let png = include_bytes!("../../assets/finder-cat.png");
    unsafe {
        fd_load(CAT, png.as_ptr(), png.len() as _);
    }
}
/// 쓰지 않는 동안 고양이 그림의 기억 공간을 돌려준다.
pub fn forget(id: i32) {
    unsafe { fd_forget(id) }
}
pub fn thumb(pixels: &[u32], w: usize, h: usize) {
    if pixels.len() == w * h && w > 0 {
        unsafe {
            fd_pixels(THUMB, pixels.as_ptr().cast(), w as _, h as _);
        }
    }
}
pub fn close() {
    unsafe { fd_close() }
}

/// 화면 모습을 시험에서 고정할 때만 쓴다.
#[derive(Clone, Copy, Default, Debug)]
pub struct Forced {
    pub scale: Option<f32>,
    pub dark: Option<bool>,
    pub contrast: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub back: u32,
    pub panel: u32,
    pub field: u32,
    pub text: u32,
    pub soft: u32,
    pub line: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub pick: u32,
    pub on_pick: u32,
    pub hover: u32,
    pub mark: u32,
    pub dark: bool,
    pub contrast: bool,
}
const fn rgb(n: u32) -> u32 {
    0xff00_0000 | n
}
impl Theme {
    pub fn now(f: Forced) -> Self {
        let mut hc = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as _,
            ..Default::default()
        };
        let on = unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cbSize,
                (&mut hc as *mut HIGHCONTRASTW).cast(),
                0,
            ) != 0
                && hc.dwFlags & HCF_HIGHCONTRASTON != 0
        };
        if on {
            let c = |n| {
                let c = unsafe { GetSysColor(n) };
                rgb((c & 255) << 16 | c & 0xff00 | c >> 16 & 255)
            };
            return Self::contrast(
                c(COLOR_WINDOW),
                c(COLOR_WINDOWTEXT),
                c(COLOR_HIGHLIGHT),
                c(COLOR_HIGHLIGHTTEXT),
            );
        }
        if f.contrast {
            return Self::contrast(rgb(0), rgb(0xffffff), rgb(0x1aebff), rgb(0));
        }
        if f.dark.unwrap_or_else(system_dark) {
            Self {
                back: rgb(0x201e1d),
                panel: rgb(0x292625),
                field: rgb(0x2e2b29),
                text: rgb(0xf2efec),
                soft: rgb(0xb5aea9),
                line: rgb(0x453f3c),
                accent: rgb(0xd3a48f),
                on_accent: rgb(0x2a1b15),
                pick: rgb(0x43332c),
                on_pick: rgb(0xf9f4f1),
                hover: rgb(0x332e2b),
                mark: rgb(0x6a4a3a),
                dark: true,
                contrast: false,
            }
        } else {
            Self {
                back: rgb(0xfcfbfa),
                panel: rgb(0xf5f2f0),
                field: rgb(0xffffff),
                text: rgb(0x231f1d),
                soft: rgb(0x6b6460),
                line: rgb(0xded8d4),
                accent: rgb(0x7a5042),
                on_accent: rgb(0xffffff),
                pick: rgb(0xefe4de),
                on_pick: rgb(0x231f1d),
                hover: rgb(0xf3eeeb),
                mark: rgb(0xf6dfc0),
                dark: false,
                contrast: false,
            }
        }
    }
    fn contrast(back: u32, text: u32, pick: u32, on: u32) -> Self {
        Self {
            back,
            panel: back,
            field: back,
            text,
            soft: text,
            line: text,
            accent: pick,
            on_accent: on,
            pick,
            on_pick: on,
            hover: back,
            mark: 0,
            dark: back & 0xff < 128,
            contrast: true,
        }
    }
    pub fn gdi(c: u32) -> u32 {
        (c & 255) << 16 | c & 0xff00 | c >> 16 & 255
    }
    pub fn kind(&self, k: Kind) -> u32 {
        if self.contrast {
            return self.text;
        }
        let (light, dark) = match k {
            Kind::Document => (0x3f7fbf, 0x7db2e3),
            Kind::Picture => (0x5f9a2c, 0x9ccc65),
            Kind::Video => (0xc73c3a, 0xe98380),
            Kind::Sound => (0xcf7a1f, 0xf0ab62),
            Kind::Bundle | Kind::Folder => (0xb98a3a, 0xe3c07e),
            _ => (0x7d7672, 0xa9a29d),
        };
        rgb(if self.dark { dark } else { light })
    }
}
fn system_dark() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut v as *mut u32).cast(),
            &mut n,
        );
    }
    v == 0
}

pub const CENTER: u32 = 1;
pub const WRAP: u32 = 4;
pub const MIDDLE: u32 = 8;
const MEASURE: u32 = 16;

pub struct Ink {
    pub size: f32,
    pub bold: bool,
    pub paint: u32,
    pub mode: u32,
}
pub fn ink(size: f32, paint: u32) -> Ink {
    Ink {
        size,
        paint,
        bold: false,
        mode: 0,
    }
}
impl Ink {
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    pub fn mode(mut self, m: u32) -> Self {
        self.mode |= m;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn area(x: f32, y: f32, w: f32, h: f32) -> Area {
    Area { x, y, w, h }
}

/// 그리는 동안만 있는 도화지. 사라질 때 화면에 옮긴다.
pub struct Canvas(());
impl Canvas {
    pub fn new(dc: HDC, x: i32, y: i32, w: i32, h: i32, scale: f32, back: u32) -> Option<Self> {
        (unsafe { fd_begin(dc, x, y, w, h, scale, back) } != 0).then_some(Self(()))
    }
    pub fn fill(&self, a: Area, r: f32, paint: u32) {
        unsafe { fd_box(a.x, a.y, a.w, a.h, r, paint, 0, 0.) }
    }
    pub fn frame(&self, a: Area, r: f32, fill: u32, line: u32, width: f32) {
        unsafe { fd_box(a.x, a.y, a.w, a.h, r, fill, line, width) }
    }
    pub fn line(&self, a: f32, b: f32, c: f32, d: f32, paint: u32, width: f32) {
        unsafe { fd_line(a, b, c, d, paint, width) }
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, fill: u32, line: u32, width: f32) {
        unsafe { fd_ring(x, y, r, fill, line, width) }
    }
    pub fn shape(&self, p: &[(f32, f32)], fill: u32, line: u32, width: f32) {
        let flat = p.iter().flat_map(|p| [p.0, p.1]).collect::<Vec<_>>();
        unsafe { fd_shape(flat.as_ptr(), p.len() as _, fill, line, width) }
    }
    pub fn text(&self, s: &str, a: Area, i: &Ink) -> f32 {
        self.marked(s, a, i, &[], 0, 0)
    }
    pub fn marked(
        &self,
        s: &str,
        a: Area,
        i: &Ink,
        marks: &[Range<usize>],
        tint: u32,
        under: u32,
    ) -> f32 {
        draw(s, a, i, marks, tint, under)
    }
    pub fn picture(&self, id: i32, a: Area) -> bool {
        unsafe { fd_picture(id, a.x, a.y, a.w, a.h) != 0 }
    }
    /// 종류마다 모양이 다르다. 색을 못 보아도 구별된다.
    pub fn kind(&self, k: Kind, x: f32, y: f32, t: &Theme, over: Option<u32>) {
        let c = over.unwrap_or(t.kind(k));
        let back = if t.contrast {
            0
        } else {
            c & 0xffffff | 0x2a00_0000
        };
        let a = area(x, y, 34., 34.);
        self.frame(a, 8., back, if t.contrast { c } else { 0 }, 1.);
        let (x, y) = (x + 7., y + 7.);
        match k {
            Kind::Document => {
                self.shape(
                    &[
                        (x + 3., y),
                        (x + 12., y),
                        (x + 17., y + 5.),
                        (x + 17., y + 20.),
                        (x + 3., y + 20.),
                        (x + 3., y),
                    ],
                    0,
                    c,
                    1.8,
                );
                for n in [8., 11.5, 15.] {
                    self.line(x + 6.5, y + n, x + 13.5, y + n, c, 1.6)
                }
            }
            Kind::Picture => {
                self.frame(area(x, y + 2., 20., 16.), 2.5, 0, c, 1.8);
                self.ring(x + 6., y + 7., 1.8, c, 0, 0.);
                self.shape(
                    &[
                        (x + 2.5, y + 16.),
                        (x + 9., y + 10.5),
                        (x + 12., y + 13.),
                        (x + 15., y + 8.5),
                        (x + 17.8, y + 12.),
                        (x + 17.8, y + 16.),
                    ],
                    c,
                    0,
                    0.,
                )
            }
            Kind::Video => {
                self.frame(area(x, y + 2., 20., 16.), 3., 0, c, 1.8);
                self.shape(
                    &[(x + 7.5, y + 6.), (x + 14., y + 10.), (x + 7.5, y + 14.)],
                    c,
                    0,
                    0.,
                )
            }
            Kind::Sound => {
                self.line(x + 7., y + 16., x + 7., y + 3.5, c, 2.);
                self.line(x + 7., y + 3.5, x + 16., y + 1.5, c, 2.4);
                self.line(x + 16., y + 14., x + 16., y + 1.5, c, 2.);
                self.ring(x + 4.6, y + 16., 2.8, c, 0, 0.);
                self.ring(x + 13.6, y + 14., 2.8, c, 0, 0.)
            }
            Kind::Bundle => {
                self.frame(area(x + 1., y + 1., 18., 18.), 2.5, 0, c, 1.8);
                for n in [3., 7., 11.] {
                    self.line(x + 8., y + n, x + 10., y + n, c, 1.8);
                    self.line(x + 10., y + n + 2., x + 12., y + n + 2., c, 1.8)
                }
            }
            Kind::Folder => self.shape(
                &[
                    (x + 1., y + 17.5),
                    (x + 1., y + 3.),
                    (x + 7.5, y + 3.),
                    (x + 9.5, y + 5.5),
                    (x + 19., y + 5.5),
                    (x + 19., y + 17.5),
                    (x + 1., y + 17.5),
                ],
                if t.contrast {
                    0
                } else {
                    c & 0xffffff | 0x6000_0000
                },
                c,
                1.8,
            ),
            Kind::Program => {
                self.frame(area(x, y + 2., 20., 16.), 2.5, 0, c, 1.8);
                self.line(x, y + 6.5, x + 20., y + 6.5, c, 1.8);
                self.shape(
                    &[(x + 4., y + 9.), (x + 7., y + 11.7), (x + 4., y + 14.4)],
                    0,
                    c,
                    1.6,
                );
                self.line(x + 9., y + 14.5, x + 14., y + 14.5, c, 1.6)
            }
            Kind::Other => self.shape(
                &[
                    (x + 3., y),
                    (x + 12., y),
                    (x + 17., y + 5.),
                    (x + 17., y + 20.),
                    (x + 3., y + 20.),
                    (x + 3., y),
                ],
                0,
                c,
                1.8,
            ),
        }
    }
    pub fn cloud(&self, x: f32, y: f32, c: u32) {
        self.ring(x + 5., y + 7., 3.4, 0, c, 1.4);
        self.ring(x + 10.5, y + 5.6, 4.2, 0, c, 1.4);
        self.line(x + 4., y + 10.6, x + 14., y + 10.6, c, 1.4)
    }
    pub fn lens(&self, x: f32, y: f32, c: u32) {
        self.ring(x + 8., y + 8., 6.5, 0, c, 2.2);
        self.line(x + 12.8, y + 12.8, x + 18., y + 18., c, 2.4)
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe { fd_end() }
    }
}
fn draw(s: &str, a: Area, i: &Ink, marks: &[Range<usize>], tint: u32, under: u32) -> f32 {
    let t = s.encode_utf16().collect::<Vec<_>>();
    let flat = marks
        .iter()
        .filter(|r| r.end <= t.len() && r.start < r.end)
        .flat_map(|r| [r.start as u32, r.end as u32])
        .collect::<Vec<_>>();
    unsafe {
        fd_text(
            t.as_ptr(),
            t.len() as _,
            a.x,
            a.y,
            a.w,
            a.h,
            i.size,
            if i.bold { 700 } else { 400 },
            i.paint,
            i.mode,
            flat.as_ptr(),
            (flat.len() / 2) as _,
            tint,
            under,
        )
    }
}
pub fn width(s: &str, size: f32, bold: bool) -> f32 {
    let i = Ink {
        size,
        bold,
        paint: 0,
        mode: MEASURE,
    };
    draw(s, area(0., 0., 4000., 100.), &i, &[], 0, 0)
}
pub fn height(s: &str, size: f32, bold: bool, w: f32) -> f32 {
    let i = Ink {
        size,
        bold,
        paint: 0,
        mode: MEASURE | WRAP,
    };
    draw(s, area(0., 0., w, 4000.), &i, &[], 0, 0)
}

pub fn font(size: f32, scale: f32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -(size * scale).round() as i32,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            0,
            0,
            CLEARTYPE_QUALITY as _,
            0,
            wide("맑은 고딕").as_ptr(),
        )
    }
}

/// 글자 방향을 바꾸는 문자와 보이지 않는 문자를 드러낸다.
pub fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if tricky(c) { '\u{fffd}' } else { c })
        .collect()
}
pub fn tricky(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{061c}')
}
