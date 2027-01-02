//! 파일명, 파일 크기, 유사도로 정리 대상을 만들지 않는다.
mod photos;
mod reader;
use crate::{
    docs::worker,
    model::{Line, Page, View},
    scan::{Control, Entry, Rows},
};
pub use photos::analyse;
pub(crate) use photos::day;
pub use reader::child;
use std::sync::Arc;
const LIMIT: usize = 64 << 20;
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub p: Vec<u32>,
}
struct Media {
    frames: Vec<Frame>,
    info: [u32; 18],
    audio: Vec<i16>,
}
pub struct Pair {
    pub a: Frame,
    pub b: Frame,
    pub heat: Frame,
    pub caption: String,
}
pub struct Gallery {
    pub pairs: Vec<Pair>,
    pub title: String,
}
impl Frame {
    fn at(&self, x: usize, y: usize, w: usize, h: usize) -> u32 {
        self.p[(y * self.h / h) * self.w + x * self.w / w]
    }
    // 투명 영역의 색도 픽셀 대조에는 포함한다. 화면에 표시할 때만 바둑판과 합성한다.
    fn show(mut self) -> Self {
        for (n, p) in self.p.iter_mut().enumerate() {
            let a = *p >> 24;
            if a == 255 {
                continue;
            }
            let bg = if ((n % self.w / 12) ^ (n / self.w / 12)) & 1 == 0 {
                241
            } else {
                190
            };
            let color = |k: u32| ((((*p >> k) & 255) * a + bg * (255 - a)) / 255) << k;
            *p = 0xff000000 | color(0) | color(8) | color(16);
        }
        self
    }
}
fn delta(a: u32, b: u32) -> u32 {
    (0..4)
        .map(|n| ((a >> (8 * n)) & 255u32).abs_diff((b >> (8 * n)) & 255u32))
        .max()
        .unwrap()
}
struct Comparison {
    pair: Pair,
    close: bool,
    bottom: bool,
    exact: bool,
    resized: bool,
}
fn compare(a: Frame, b: Frame, video: bool, c: &Control) -> Result<Comparison, String> {
    let resized = (a.w, a.h) != (b.w, b.h);
    // 픽셀 수가 같으면 더 넓은 쪽을 써서 파일명 순서와 무관하게 같은 격자를 쓴다.
    let (w, h) = if (a.p.len(), a.w) >= (b.p.len(), b.w) {
        (a.w, a.h)
    } else {
        (b.w, b.h)
    };
    let mut heat = Frame {
        w,
        h,
        p: Vec::with_capacity(w * h),
    };
    let (mut sum, mut changed, mut strong, mut high, mut peak) =
        (0u64, 0usize, 0usize, 0usize, 0u32);
    for y in 0..h {
        if y % 64 == 0 && !c.tick(0) {
            return Err("취소".into());
        }
        for x in 0..w {
            let u = a.at(x, y, w, h);
            let v = b.at(x, y, w, h);
            let d = delta(u, v);
            peak = peak.max(d);
            sum += d as u64;
            changed += usize::from(d != 0);
            if d > 45 {
                strong += 1;
                high += usize::from(y * 3 < h * 2)
            }
            let gray = ((v & 255) + ((v >> 8) & 255) + ((v >> 16) & 255)) / 8;
            heat.p.push(if d == 0 {
                gray * 0x010101
            } else {
                0xff0000 | (160 - d.min(160)) << 8
            });
        }
    }
    let exact = !resized && changed == 0;
    // 두 가로세로비 중 큰 값을 기준으로 1%까지 허용한다.
    let (left, right) = (a.w * b.h, a.h * b.w);
    let aspect = left.abs_diff(right) * 100 <= left.max(right);
    let mean = sum as f64 / (w * h) as f64;
    // 그림은 한 점만 달라도 동일 판정을 하지 않는다. 국소적인 변화는 재압축 후보에서도 제외한다.
    let close = aspect
        && if video {
            mean < 5. && strong < 8
        } else if resized {
            mean < 9. && strong * 100 < w * h * 3
        } else {
            mean < 9. && peak < 65 && changed * 10 > w * h
        };
    let bottom = strong >= 8 && high * 20 <= strong;
    let caption = format!(
        "{}×{}  /  {}×{}   ·   비교 격자에서 다른 점 {}개   ·   최대 차이 {peak}/255",
        a.w, a.h, b.w, b.h, changed
    );
    Ok(Comparison {
        pair: Pair {
            a: a.show(),
            b: b.show(),
            heat,
            caption,
        },
        exact,
        resized,
        close,
        bottom,
    })
}
fn read(r: &Entry, c: &Control, video: bool, audio: bool) -> Result<Media, String> {
    let kind = if video && audio {
        "mp4-audio"
    } else {
        r.ext.as_str()
    };
    if !matches!(
        (video, r.ext.as_str()),
        (true, "mp4") | (false, "jpg" | "jpeg" | "png")
    ) {
        return Err(if video {
            "MP4 두 개를 선택하세요."
        } else {
            "PNG 또는 JPEG 두 개를 선택하세요."
        }
        .into());
    }
    let input = worker::load(r, c, if video { LIMIT } else { 32 << 20 })?;
    let data = worker::run(input, c, "--visual", kind, 36_000_073)?;
    reader::unpack(&data, video)
}
fn description(m: &Media, video: bool) -> String {
    let t = m.info;
    if video {
        format!("{}×{} · {:.2}초", t[3], t[4], t[2] as f64 / 1000.)
    } else {
        format!("{}×{} · 방향 {}", m.frames[0].w, m.frames[0].h, t[2])
    }
}
fn movie_label(flags: &[bool], subtitles: bool, ms: u32) -> &'static str {
    let count = flags.iter().filter(|&&v| v).count();
    if ms > 500 {
        return "길이 다름 · 편집 구간 확인";
    }
    if subtitles {
        return "아래쪽만 다름 · 자막 변경 가능";
    }
    if count == flags.len() {
        return "화면 표본 유사 · 전체 확인 필요";
    }
    if count > 0 && count <= flags.len() / 2 && flags[..count].iter().all(|&v| v) {
        return "도입부만 유사 · 다른 강의";
    }
    if count > 0 {
        "일부 구간만 유사 · 별도 영상"
    } else {
        "다른 화면 · 별도 영상"
    }
}
pub fn render(rows: Arc<Rows>, v: &View, c: &Control) -> Result<Page, String> {
    let video = v.mode == 61;
    if video && !cfg!(feature = "video") {
        return Err("영상 모듈이 없는 빌드입니다. 다른 비교는 사용할 수 있습니다.".into());
    }
    let mut ix = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| v.selected.contains(&r.path).then_some(i))
        .collect::<Vec<_>>();
    if ix.len() != 2 {
        return Err("파일 찾기에서 두 파일을 선택하세요.".into());
    }
    ix.sort_by_key(|&i| &rows[i].path);
    let audio = v.acoustic && cfg!(feature = "fingerprint");
    let small = v.mode == 99;
    let decode = |i: usize| {
        if small {
            photos::thumbnail(&rows[i], c)
        } else {
            read(&rows[i], c, video, audio)
        }
    };
    let a = decode(ix[0]).map_err(|s| format!("A 읽지 못함 · {s}"))?;
    let b = decode(ix[1]).map_err(|s| format!("B 읽지 못함 · {s}"))?;
    let desc = [description(&a, video), description(&b, video)];
    let lossy = ix.iter().any(|&i| rows[i].ext != "png");
    let mut pairs = vec![];
    let mut flags = vec![];
    let mut sub = false;
    let mut other = false;
    let mut title = "다른 그림 · 따로 보관";
    let mut note = String::new();
    for (i, (x, y)) in a.frames.into_iter().zip(b.frames).enumerate() {
        let r = compare(x, y, video, c)?;
        let mut pair = r.pair;
        if video {
            flags.push(r.close);
            sub |= r.bottom;
            other |= !r.close && !r.bottom;
            let s = format!(
                "A {:.2}초 / B {:.2}초  {}",
                a.info[5 + i] as f64 / 1000.,
                b.info[5 + i] as f64 / 1000.,
                if r.close {
                    "유사"
                } else if r.bottom {
                    "하단 차이"
                } else {
                    "다름"
                }
            );
            note += &format!("{s}\r\n");
            pair.caption = format!("{s}   ·   {}", pair.caption);
        } else {
            title = if small {
                "축소본으로만 비교 · 원본 미확인"
            } else if r.exact {
                "같은 픽셀"
            } else if r.resized && r.close {
                "크기 변경 후보"
            } else if lossy && r.close {
                "다시 압축한 후보"
            } else {
                "픽셀 차이 · 별도 그림"
            };
            note += &pair.caption;
        }
        pairs.push(pair)
    }
    if video {
        title = movie_label(&flags, sub && !other, a.info[2].abs_diff(b.info[2]));
        let sound = if !audio {
            "음향 지문 꺼짐".into()
        } else if a.audio.is_empty() || b.audio.is_empty() {
            "음향 비교 불가 · 소리 없음 또는 미지원".into()
        } else {
            crate::music::audio_label(&a.audio, &b.audio, c)?
        };
        note = format!(
            "화면 12곳 중 {}곳 유사\r\n{}\r\n화면에 박힌 자막만 확인합니다.\r\n\r\n{note}",
            flags.iter().filter(|&&v| v).count(),
            sound
        );
    }
    let mut p = Page {
        rows,
        summary: format!("{title} · 정리 후보 제외"),
        ..Default::default()
    };
    p.note = format!(
        "{title}\r\n두 파일 모두 보존합니다.\r\n[나란히 보기]에서 확대하고 차이를 확인하세요.\r\n\r\nA {}\r\nB {}\r\n\r\n{note}",
        desc[0], desc[1]
    );
    for ((i, label), kind) in ix.into_iter().zip(["A", "B"]).zip(desc) {
        let r = &p.rows[i];
        r.reader()
            .map_err(|_| "파일이 바뀌었습니다. 다시 검사하세요.")?;
        p.items.push(Line {
            index: Some(i),
            title: format!(
                "{label}  {}",
                r.path.file_name().unwrap_or_default().to_string_lossy()
            ),
            size: r.meta.size,
            kind,
            detail: p.note.clone(),
            ..Default::default()
        });
    }
    p.gallery = Some(Gallery {
        pairs,
        title: title.into(),
    });
    Ok(p)
}
/// 파인더 미리보기용 작은 그림. 원본은 격리된 자식이 읽는다.
pub fn small(p: &std::path::Path) -> Option<Frame> {
    use crate::scan::{Role, blocked_path, meta, open};
    let path = crate::list::long(p);
    let attrs = std::os::windows::fs::MetadataExt::file_attributes(&path.symlink_metadata().ok()?);
    if attrs & crate::scan::ONLINE != 0 || blocked_path(&path, attrs) {
        return None;
    }
    let m = meta(&open(&path, false).ok()?).ok()?;
    let r = Entry::new(path, m, Role::Target);
    let m = photos::thumbnail(&r, &Control::default()).ok()?;
    m.frames.into_iter().next()
}
pub fn tile(r: &Entry, c: &Control) -> Option<Vec<u32>> {
    let m = photos::thumbnail(r, c).ok()?;
    let f = m.frames.into_iter().next()?.show();
    let side = 144;
    let w = (f.w * side / f.w.max(f.h)).max(1);
    let h = (f.h * side / f.w.max(f.h)).max(1);
    let mut pixels = vec![0xfff3f5f3; side * side];
    for y in 0..h {
        for x in 0..w {
            pixels[(y + (side - h) / 2) * side + x + (side - w) / 2] = f.at(x, y, w, h);
        }
    }
    Some(pixels)
}
pub(crate) fn valid_copy(data: &[u8]) -> bool {
    reader::unpack(data, false)
        .is_ok_and(|m| m.info[0] <= 256 && m.info[1] <= 256 && m.info[3] > 0 && m.info[4] > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alpha_and_one_point() {
        let a = || Frame {
            p: vec![0xff001122; 10000],
            w: 100,
            h: 100,
        };
        for v in [0xff001123, 0xfe001122, 0x00001122] {
            let mut b = a();
            b.p[9999] = v;
            let r = compare(a(), b, false, &Control::default()).unwrap();
            assert!(!r.exact && !r.close);
            assert_eq!(r.pair.heat.p[9999] >> 16, 255);
        }
    }
    #[test]
    fn resize_order() {
        let frame = |w, h| Frame {
            w,
            h,
            p: vec![0xff001122; w * h],
        };
        for (width, expected) in [(98, false), (99, true), (101, true)] {
            for (a, b) in [(width, 100), (100, width)] {
                let r = compare(frame(a, 100), frame(b, 100), false, &Control::default()).unwrap();
                assert!(r.resized && !r.exact);
                assert_eq!(r.close, expected);
            }
        }
    }

    #[test]
    fn equal_area_grid_order() {
        let grid = |swap| {
            let (w, h) = (202, 201);
            let a = Frame {
                w,
                h,
                p: vec![0; w * h],
            };
            let mut b = Frame {
                w: h,
                h: w,
                p: vec![0; w * h],
            };
            b.p[0] = 255;
            let (a, b) = if swap { (b, a) } else { (a, b) };
            let heat = compare(a, b, false, &Control::default()).unwrap().pair.heat;
            (
                heat.w,
                heat.h,
                heat.p.iter().filter(|&&p| p >> 16 == 255).count(),
            )
        };
        assert_eq!(grid(false), grid(true));
    }

    #[test]
    fn sequence() {
        assert!(movie_label(&[true, false, false], false, 0).contains("도입부"));
        assert!(movie_label(&[false, true, false], false, 0).contains("일부"));
        assert!(movie_label(&[true, false, false], false, 5000).contains("길이"));
        assert!(movie_label(&[true, true], false, 800).contains("길이"));
    }
}
