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
pub(crate) fn day(s: &str) -> Option<String> {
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
        let mut tones = [0; 16];
        for v in self.0 {
            tones[(v >> 4) as usize] += 1;
        }
        if contrast < 64 * 7 || tones.iter().any(|&n| n >= 48) {
            return None;
        }
        Some(
            self.0
                .iter()
                .enumerate()
                .fold(0, |v, (i, n)| v | (((*n as u32) > avg) as u64) << i),
        )
    }
    fn rotated(&self) -> Self {
        Self(std::array::from_fn(|i| self.0[(7 - i % 8) * 8 + i / 8]))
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
    fine: BTreeMap<(usize, u16), Vec<usize>>,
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
        let r1 = p.rotated();
        let r2 = r1.rotated();
        let r3 = r2.rotated();
        let mut near = BTreeSet::new();
        // 넓은 버킷에서 잘린 후반 자료도 인접한 두 줄이 맞으면 다시 후보로 만난다.
        for rotation in [&p, &r1, &r2, &r3] {
            if let Some(other) = rotation.signature() {
                for n in 0..4 {
                    if let Some(bin) = self.fine.get(&(n, (other >> (n * 16)) as u16)) {
                        near.extend(bin.iter().copied());
                    }
                }
            }
        }
        for n in 0..4 {
            let bin = self.fine.entry((n, (bits >> (n * 16)) as u16)).or_default();
            if bin.len() < 64 {
                bin.push(i)
            } else {
                self.overflow += 1
            }
        }
        for rotation in [&r1, &r2, &r3] {
            if let Some(other) = rotation.signature() {
                for n in 0..8 {
                    if let Some(bin) = self.bins.get(&(n, (other >> (n * 8)) as u8)) {
                        near.extend(bin.iter().copied());
                    }
                }
            }
        }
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
                let d = [&p, &r1, &r2, &r3]
                    .iter()
                    .map(|v| v.difference(&self.prints[&j]))
                    .min()
                    .unwrap();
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
    let mut times = BTreeMap::<usize, (String, String, String, u32)>::new();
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
                Arc::make_mut(&mut page.photos).insert(
                    Key::from(r.as_ref()),
                    crate::model::PhotoInfo {
                        taken: date.into(),
                        device: t.device.clone(),
                        conflict,
                    },
                );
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
                if !conflict && !t.device.is_empty() && !date.is_empty() {
                    let seconds = t.taken[11..]
                        .split(':')
                        .fold(0, |acc, v| acc * 60 + v.parse::<u32>().unwrap_or(0));
                    times.insert(
                        i,
                        (date.to_owned(), t.device.clone(), t.offset.clone(), seconds),
                    );
                }
                detail += &format!(
                    "\r\n파일 생성 {} · 수정 {}",
                    crate::model::date(r.meta.created),
                    crate::model::date(r.meta.modified)
                );
                let print = Print::from(&m.frames[0]);
                if print.signature().is_none() {
                    detail += "\r\n배경이 많거나 밝기 정보가 적어 후보 판단을 보류했어요.";
                }
                for (d, j) in index.add(i, print) {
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
        let relation = match (times.get(a), times.get(b)) {
            (Some(x), Some(y))
                if x.0 == y.0 && x.1 == y.1 && x.2 == y.2 && x.3.abs_diff(y.3) <= 3 =>
            {
                "같은 기기 · 3초 이내 연속 촬영 후보 · 둘 다 보관"
            }
            (Some(x), Some(y))
                if x.0 == y.0 && x.1 == y.1 && x.2 == y.2 && x.3.abs_diff(y.3) <= 1800 =>
            {
                "같은 기기 · 30분 이내 행사 후보"
            }
            _ => "같은 장면일 수 있어요.",
        };
        for &i in [a, b] {
            page.items.push(Line{index:Some(i),size:page.rows[i].meta.size,kind:format!("후보 {} · 축소",n+1),detail:format!("회전 4방향 중 축소 화면 밝기 차이 평균 최솟값 {:.1}/255\r\n{relation} 두 행을 선택해 비교하거나 별개 자료로 남기세요. 색·원본은 미확인입니다.",*d as f32/64.),..Default::default()})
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
        "{}\r\n직접 대조한 쌍 다음에 날짜별 목록이 있습니다. 후보는 전이되지 않아요. 원본 변경 0 · 사본 생성 0\r\n사진을 다시 누르면 날짜별로 볼 수 있어요. 예) 촬영일:2025-01  기기:Galaxy  촬영일:미상",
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
    #[ignore = "별도 최적화 빌드에서 32000개 특징 검색, 원본 해독은 제외"]
    fn feature_scale08() {
        let mut seed = 5813267_u64;
        let mut index = Index::default();
        let started = std::time::Instant::now();
        let mut pairs = 0;
        let mut hits = 0;
        let mut original = Print([0; 64]);
        for i in 0..32000 {
            let item = if i % 20 == 19 {
                original.rotated()
            } else {
                original = Print(std::array::from_fn(|_| {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    (seed >> 56) as u8
                }));
                original.clone()
            };
            let found = index.add(i, item);
            pairs += found.len();
            if i % 20 == 19 && found.contains(&(0, i - 1)) {
                hits += 1
            }
        }
        println!(
            "32000 특징 · {}회 대조 · {pairs}쌍 · 회전 {hits}/1600 · 상한 초과 {} · {:?}",
            index.checked,
            index.overflow,
            started.elapsed()
        );
        assert_eq!(index.prints.len(), 32000);
        assert_eq!(pairs, hits);
        assert_eq!(hits, 1600);
        assert!(index.overflow > 0);
    }
    #[test]
    fn f13_f16() {
        let mut x = Index::default();
        let mut screen = Print([0; 64]);
        screen.0[10..18].fill(225);
        assert!(screen.signature().is_none());
        let mut images = Index::default();
        let scene = Print(std::array::from_fn(|i| (i * 4) as u8));
        images.add(0, scene.clone());
        assert_eq!(images.add(1, scene.rotated()), vec![(0, 0)]);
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
        let mut full = Index::default();
        // 가로 한 줄마다 비트가 다른 조합. 8비트 버킷은 가득 차도 두 줄 조합은 남는다.
        for i in 0..128 {
            full.add(
                i,
                Print(std::array::from_fn(|j| {
                    if (j / 8) % 2 == i / 64 {
                        scene.0[j]
                    } else {
                        255 - scene.0[j]
                    }
                })),
            );
        }
        full.add(128, scene.clone());
        assert!(full.add(129, scene.rotated()).contains(&(0, 128)));
    }
}
