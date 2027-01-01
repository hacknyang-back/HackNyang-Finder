//! 축소 화면의 쌍별 후보. 이 결과는 정리 계획에 전달하지 않는다.
use super::*;
use crate::collections::Key;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn thumbnail(r: &Entry, c: &Control) -> Result<Media, String> {
    if !matches!(r.ext.as_str(), "jpg" | "jpeg" | "png") {
        return Err("목록만 지원 · 코덱 미확인".into());
    }
    if r.meta.links != 1 {
        return Err("다른 링크의 범위 미확인".into());
    }
    let input = worker::load(r, c, 32 << 20)?;
    let data = worker::run(
        input,
        c,
        "--visual",
        &format!("thumb-{}", r.ext),
        256 * 256 * 4 + 73,
    )?;
    let m = reader::unpack(&data, false)?;
    let [w, h] = [m.info[3], m.info[4]];
    if m.info[0] > 256
        || m.info[1] > 256
        || w == 0
        || h == 0
        || w > 16384
        || h > 16384
        || w * h > 50_000_000
    {
        return Err("축소 응답 크기 오류".into());
    }
    Ok(m)
}
#[derive(Default, Debug)]
struct Tags {
    taken: String,
    offset: String,
    device: String,
    gps: bool,
}
fn day(s: &str) -> Option<String> {
    if s.len() != 8 || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let y = s[..4].parse::<u32>().ok()?;
    let m = s[4..6].parse::<usize>().ok()?;
    let d = s[6..].parse::<usize>().ok()?;
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let end = *[
        0,
        31,
        28 + leap as usize,
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ]
    .get(m)?;
    (y >= 1800 && d != 0 && d <= end).then(|| format!("{y:04}-{m:02}-{d:02}"))
}
fn name_day(name: &str) -> Option<String> {
    let digits = name.replace(['-', '_', '.', ':'], "");
    digits
        .split(|c: char| !c.is_ascii_digit())
        .find_map(|s| day(s.get(..8)?))
}
fn tiff(b: &[u8]) -> Option<Tags> {
    let le = match b.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let u = |pos: usize, n: usize| -> Option<usize> {
        let mut a = 0;
        for i in 0..n {
            a = (a << 8) | (*b.get(pos + if le { n - i - 1 } else { i })? as usize)
        }
        Some(a)
    };
    let mut tags = Tags::default();
    let mut at = u(4, 4)?;
    for sub in [false, true] {
        if at < 8 {
            return None;
        }
        let count = u(at, 2)?;
        if count > 512 {
            return None;
        }
        let mut next = None;
        for i in 0..count {
            let e = at + 2 + i * 12;
            let tag = u(e, 2)?;
            if !sub && tag == 0x8825 {
                tags.gps = true;
                continue;
            }
            if !sub && tag == 0x8769 {
                next = Some(u(e + 8, 4)?);
                continue;
            }
            if !matches!((sub, tag), (false, 271 | 272) | (true, 0x9003 | 0x9011))
                || u(e + 2, 2)? != 2
            {
                continue;
            }
            let len = u(e + 4, 4)?;
            if len > 100 {
                continue;
            }
            let p = if len <= 4 { e + 8 } else { u(e + 8, 4)? };
            let s = std::str::from_utf8(b.get(p..p + len)?)
                .ok()?
                .trim_end_matches('\0')
                .trim();
            if !s.is_ascii() || s.chars().any(char::is_control) {
                continue;
            }
            match tag {
                271 | 272 => {
                    tags.device.push_str(s);
                    tags.device.push(' ')
                }
                0x9003 if s.len() == 19 && s.as_bytes()[10] == b' ' => {
                    let clock = &s[11..];
                    if let Some(d) = day(&s[..10].replace(':', ""))
                        && valid_clock(clock, 23)
                    {
                        tags.taken = format!("{d} {clock}")
                    }
                }
                0x9011 if zone(s) => tags.offset = s.into(),
                _ => (),
            }
        }
        if let Some(x) = next { at = x } else { break }
    }
    Some(tags)
}
fn valid_clock(s: &str, max: u8) -> bool {
    let fields = s.split(':').collect::<Vec<_>>();
    fields.len() == 3
        && fields.iter().enumerate().all(|(i, x)| {
            x.len() == 2
                && x.bytes().all(|c| c.is_ascii_digit())
                && x.parse::<u8>()
                    .is_ok_and(|v| v <= if i == 0 { max } else { 59 })
        })
}
fn zone(s: &str) -> bool {
    s.len() == 6
        && s.starts_with(['+', '-'])
        && valid_clock(&format!("{}:00", &s[1..]), 14)
        && (!s[1..].starts_with("14") || s.ends_with(":00"))
}
fn tags(r: &Entry) -> Option<Tags> {
    use std::io::Read;
    if !matches!(r.ext.as_str(), "jpg" | "jpeg") || r.sensitive() || r.meta.links != 1 {
        return None;
    }
    let mut b = vec![];
    r.reader().ok()?.take(256 << 10).read_to_end(&mut b).ok()?;
    let mut data = b.strip_prefix(&[255, 216])?;
    for _ in 0..128 {
        if data.first() != Some(&255) || matches!(data.get(1)?, 218 | 217) {
            break;
        }
        let len = u16::from_be_bytes(data.get(2..4)?.try_into().ok()?) as usize;
        if len < 2 {
            break;
        }
        if data[1] == 225
            && let Some(exif) = data.get(4..2 + len)?.strip_prefix(b"Exif\0\0")
        {
            return tiff(exif);
        }
        data = data.get(2 + len..)?;
    }
    None
}

#[derive(Clone)]
struct Print([u8; 64]);
impl Print {
    fn from(f: &Frame) -> Self {
        let mut sum = [0u64; 64];
        let mut count = [0u32; 64];
        for (y, row) in f.p.chunks_exact(f.w).enumerate() {
            for (x, &p) in row.iter().enumerate() {
                let i = (y * 8 / f.h) * 8 + x * 8 / f.w;
                let light = (p & 255) * 11 + ((p >> 8) & 255) * 59 + ((p >> 16) & 255) * 30;
                sum[i] += (light / 100) as u64;
                count[i] += 1
            }
        }
        Self(std::array::from_fn(|i| {
            (sum[i] / count[i].max(1) as u64) as u8
        }))
    }
    fn signature(&self) -> Option<u64> {
        let avg = self.0.iter().map(|n| *n as u32).sum::<u32>() / 64;
        let contrast = self.0.iter().map(|n| avg.abs_diff(*n as u32)).sum::<u32>();
        if contrast < 64 * 7 {
            return None;
        }
        Some(
            self.0
                .iter()
                .enumerate()
                .fold(0, |v, (i, n)| v | (((*n as u32) > avg) as u64) << i),
        )
    }
    fn difference(&self, b: &Self) -> u32 {
        self.0
            .iter()
            .zip(b.0)
            .map(|(x, y)| x.abs_diff(y) as u32)
            .sum()
    }
}
#[derive(Default)]
struct Index {
    bins: BTreeMap<(usize, u8), Vec<usize>>,
    prints: BTreeMap<usize, Print>,
    checked: usize,
    overflow: usize,
    flat: usize,
}
impl Index {
    fn add(&mut self, i: usize, p: Print) -> Vec<(u32, usize)> {
        let Some(bits) = p.signature() else {
            self.flat += 1;
            return vec![];
        };
        let mut near = BTreeSet::new();
        for n in 0..8 {
            let bin = self.bins.entry((n, (bits >> (n * 8)) as u8)).or_default();
            near.extend(bin.iter().copied());
            if bin.len() < 64 {
                bin.push(i)
            } else {
                self.overflow += 1
            }
        }
        self.checked += near.len();
        let mut result = near
            .into_iter()
            .filter_map(|j| {
                let d = p.difference(&self.prints[&j]);
                (d <= 64 * 6).then_some((d, j))
            })
            .collect::<Vec<_>>();
        result.sort_unstable();
        self.overflow += result.len().saturating_sub(24);
        result.truncate(24);
        self.prints.insert(i, p);
        result
    }
}
pub fn analyse(page: &mut Page, found: &[usize], v: &View, c: &Control) -> Result<(), String> {
    let mut ids = found
        .iter()
        .copied()
        .filter(|&i| {
            matches!(
                page.rows[i].ext.as_str(),
                "jpeg" | "jpg" | "png" | "heic" | "heif" | "gif" | "webp" | "avif"
            )
        })
        .collect::<Vec<_>>();
    ids.sort_unstable_by(|&a, &b| page.rows[a].path.cmp(&page.rows[b].path));
    let total = ids.len();
    let mut index = Index::default();
    let mut edges = Vec::new();
    let mut read = 0;
    let mut dated = vec![];
    for &i in ids.iter().take(32000) {
        if !c.tick(0) {
            return Err("취소".into());
        }
        let r = &page.rows[i];
        let mut detail = String::new();
        let label = match thumbnail(r, c) {
            Ok(m) => {
                read += 1;
                let t = tags(r).unwrap_or_default();
                let named = name_day(&r.name).unwrap_or_default();
                let date = t.taken.get(..10).unwrap_or("");
                let conflict = !date.is_empty() && !named.is_empty() && date != named;
                let offset = if t.offset.is_empty() {
                    "시간대 미상"
                } else {
                    &t.offset
                };
                let gps = if t.gps {
                    "GPS 태그 있음"
                } else {
                    "위치 정보 미확인"
                };
                detail = format!(
                    "원본 {}×{} · 방향 {}\r\n촬영 {} {offset}\r\n기기 {}\r\n파일명 날짜 {named}\r\n{gps}\r\n수정일과 촬영일은 다를 수 있어요. 축소 화면만 비교했어요.",
                    m.info[3], m.info[4], m.info[2], t.taken, t.device
                );
                for (d, j) in index.add(i, Print::from(&m.frames[0])) {
                    let a = Key::from(page.rows[j].as_ref());
                    let b = Key::from(r.as_ref());
                    if !v.book.dismissed.contains(&(a, b)) && edges.len() < 64000 {
                        edges.push((d, j, i))
                    } else if edges.len() >= 64000 {
                        index.overflow += 1
                    }
                }
                if conflict {
                    "날짜 충돌".to_string()
                } else if !date.is_empty() {
                    format!("{date} 촬영")
                } else if !named.is_empty() {
                    format!("{named} 이름 추정")
                } else {
                    "촬영일 미상".into()
                }
            }
            Err(e) => {
                detail.push_str(&e);
                "확인 못함".into()
            }
        };
        dated.push(Line {
            index: Some(i),
            size: r.meta.size,
            detail,
            kind: label,
            ..Default::default()
        })
    }
    edges.sort_unstable();
    for (n, (d, a, b)) in edges.iter().enumerate() {
        for &i in [a, b] {
            page.items.push(Line{index:Some(i),size:page.rows[i].meta.size,kind:format!("후보 {} · 축소",n+1),detail:format!("두 축소 화면의 밝기 차이 평균 {:.1}/255\r\n같은 장면일 수 있어요. 두 행을 선택해 비교하거나 별개 자료로 남기세요. 색·원본은 미확인입니다.",*d as f32/64.),..Default::default()})
        }
    }
    dated.sort_by(|a, b| a.kind.cmp(&b.kind));
    page.items.extend(dated);
    page.summary = format!(
        "축소 해독 {read}/{total} · 후보 {}쌍 · 특징 대조 {} · 저정보 {} · 한도 초과 {} · 정리 제외",
        edges.len(),
        index.checked,
        index.flat,
        index.overflow + total.saturating_sub(32000)
    );
    page.note = format!(
        "{}\r\n직접 대조한 쌍 다음에 날짜별 목록이 있습니다. 후보는 전이되지 않아요. 원본 변경 0 · 사본 생성 0",
        page.summary
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn f10_date() {
        assert_eq!(
            name_day("IMG_20240229_114400").as_deref(),
            Some("2024-02-29")
        );
        assert!(day("20230229").is_none());
        assert!(!zone("-15:60") && !zone("+14:30") && zone("+09:00"));
        for n in 0..512 {
            assert!(tiff(&vec![0xff; n]).is_none())
        }
    }
    #[test]
    fn f13_f16() {
        let mut x = Index::default();
        let p = |n: u8| {
            Print(std::array::from_fn(|i| {
                if i % 2 == 0 { 20 + n } else { 130 + n }
            }))
        };
        assert!(x.add(0, p(0)).is_empty());
        assert_eq!(x.add(1, p(4)).len(), 1);
        assert_eq!(x.add(2, p(8)), vec![(256, 1)]);
        for i in 3..32000 {
            x.add(i, Print([0; 64]));
        }
        assert_eq!(x.flat, 31997);
        for i in 32000..32100 {
            x.add(i, p(3));
        }
        assert!(x.overflow > 0);
    }
}
