#[cfg(feature = "fingerprint")]
mod fingerprint;
mod mp3;
use crate::{
    docs::worker,
    model::View,
    model::{Line, Page},
    scan::{Control, Rows},
};
use mp3::*;
use std::{
    cell::RefCell,
    io::{Read, Write},
    sync::Arc,
};

unsafe extern "C" {
    fn finder_decode(src: *const u8, n: u32, out: *mut i16, capacity: u32, rate: u32) -> u32;
}
unsafe extern "system" {
    fn PlaySoundW(sound: *const u16, module: usize, flags: u32) -> i32;
}
pub fn child() {
    let mut input = Vec::new();
    if std::io::stdin()
        .take(INPUT as u64 + 1)
        .read_to_end(&mut input)
        .is_err()
    {
        return;
    }
    let Ok(track) = parse(&input) else { return };
    if track.audio != (0..input.len()) {
        return;
    }
    let mut samples = vec![0i16; MAX];
    // 이 호출은 고정 길이 버퍼만 빌리며 반환 전에 모든 COM 객체를 해제한다.
    let n = unsafe {
        finder_decode(
            input.as_ptr(),
            input.len() as u32,
            samples.as_mut_ptr(),
            MAX as u32,
            track.hz as u32,
        )
    } as usize;
    if n == 0 || n > MAX {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(samples.as_ptr().cast::<u8>(), n * 2) };
    let _ = std::io::stdout().write_all(bytes);
}
struct Song {
    raw: Vec<u8>,
    info: Track,
    pcm: Vec<i16>,
}
impl Song {
    fn read(r: &crate::scan::Entry, c: &Control) -> Result<Self, String> {
        if r.ext != "mp3" {
            return Err("MP3 두 개를 선택하세요.".into());
        }
        let raw = worker::load(r, c, INPUT)?;
        let info = parse(&raw)?;
        let data = worker::run(
            raw[info.audio.clone()].to_vec(),
            c,
            "--read-mp3",
            "mp3",
            2 * MAX,
        )?;
        if data.is_empty()
            || !data.len().is_multiple_of(2)
            || ((data.len() / 2) as f64 / RATE as f64 - info.seconds).abs() > 0.16
        {
            return Err("MP3 해독 실패 · 손상 또는 Windows 미디어 기능 확인".into());
        }
        let pcm = data
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(i16::from_le_bytes)
            .collect();
        Ok(Self { raw, info, pcm })
    }
    fn text(&self) -> String {
        let t = &self.info;
        let mut s = format!(
            "{:.2}초 · {} kbps · {} Hz\r\n{} B · {}",
            t.seconds,
            t.kbps,
            t.hz,
            self.raw.len(),
            t.encoding
        );
        for (key, value) in LABELS.iter().zip(&t.tags) {
            s += &format!("\r\n{key}  {value}")
        }
        s
    }
    fn frames(&self) -> &[u8] {
        &self.raw[self.info.audio.clone()]
    }
}
pub(crate) fn audio_label(_a: &[i16], _b: &[i16], _c: &Control) -> Result<String, String> {
    #[cfg(feature = "fingerprint")]
    {
        let r = fingerprint::compare(_a, _b, _c)?;
        Ok(format!("음향 · {}", r.label))
    }
    #[cfg(not(feature = "fingerprint"))]
    {
        Ok("음향 지문 없음".into())
    }
}
struct Verdict {
    label: &'static str,
    detail: String,
    start: [usize; 2],
}
impl Verdict {
    fn plain(label: &'static str) -> Self {
        Self {
            label,
            detail: String::new(),
            start: [0; 2],
        }
    }
}
fn judge(a: &Song, b: &Song, enabled: bool, _c: &Control) -> Result<Verdict, String> {
    if a.frames() == b.frames() {
        return Ok(Verdict::plain(if a.raw == b.raw {
            "파일 전체 일치"
        } else {
            "오디오 데이터 일치, 태그 다름"
        }));
    }
    if enabled {
        #[cfg(feature = "fingerprint")]
        return fingerprint::compare(&a.pcm, &b.pcm, _c);
    }
    Ok(Verdict::plain("프레임 다름 · 음향 지문 꺼짐"))
}
pub struct Preview {
    pcm: [Vec<i16>; 2],
    start: [usize; 2],
}
pub fn render(rows: Arc<Rows>, v: &View, c: &Control) -> Result<Page, String> {
    let mut ix = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| v.selected.contains(&r.path).then_some(i))
        .collect::<Vec<_>>();
    if ix.len() != 2 {
        return Err("파일 찾기에서 MP3 두 개를 선택하세요.".into());
    }
    ix.sort_by_key(|&i| &rows[i].path);
    let mut p = Page {
        rows,
        ..Default::default()
    };
    let a = Song::read(&p.rows[ix[0]], c).map_err(|e| format!("A 읽지 못함 · {e}"))?;
    let b = Song::read(&p.rows[ix[1]], c).map_err(|e| format!("B 읽지 못함 · {e}"))?;
    for &i in &ix {
        p.rows[i]
            .reader()
            .map_err(|_| "파일 변경 · 다시 검사하세요")?;
    }
    let verdict = judge(&a, &b, v.acoustic, c)?;
    let mut diff = vec![];
    for (i, key) in LABELS.iter().enumerate() {
        if a.info.tags[i] != b.info.tags[i]
            || (i == 4
                && a.info.art.iter().map(|r| &a.raw[r.clone()]).ne(b
                    .info
                    .art
                    .iter()
                    .map(|r| &b.raw[r.clone()])))
        {
            diff.push(*key)
        }
    }
    let tags = if diff.is_empty() {
        "표시 항목 차이 없음".into()
    } else {
        format!("차이 · {}", diff.join(", "))
    };
    p.summary = format!("{} · 정리 후보 제외", verdict.label);
    p.note = format!(
        "{}\r\n{}\r\n{}\r\n\r\n두 파일 모두 보존합니다.\r\n비트레이트만으로 원본을 알 수 없습니다.",
        verdict.label, tags, verdict.detail
    );
    for ((i, s), id) in ix.into_iter().zip([&a, &b]).zip(["A", "B"]) {
        let name = p.rows[i]
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let desc = s.text();
        p.note += &format!("\r\n\r\n{id}  {name}\r\n{desc}");
        p.items.push(Line {
            index: Some(i),
            title: format!("{id}   {name}"),
            size: s.raw.len() as u64,
            kind: format!("{} kbps", s.info.kbps),
            detail: format!(
                "{}\r\n{desc}",
                p.note.lines().take(2).collect::<Vec<_>>().join("\r\n")
            ),
            ..Default::default()
        });
    }
    p.preview = Some(Preview {
        pcm: [a.pcm, b.pcm],
        start: verdict.start,
    });
    Ok(p)
}
// PlaySound는 비동기 재생 중 버퍼를 빌린다. 중지 확인 전까지 메모리를 유지한다.
thread_local! {static PLAYING:RefCell<Option<Vec<u8>>>=const{RefCell::new(None)};}
pub fn stop() -> bool {
    PLAYING.with_borrow_mut(|buf| {
        if buf.is_some() && unsafe { PlaySoundW(std::ptr::null(), 0, 0) } == 0 {
            return false;
        }
        *buf = None;
        true
    })
}
fn wave(samples: &[i16]) -> Vec<u8> {
    let size = (samples.len() * 2) as u32;
    let mut data = b"RIFF".to_vec();
    data.extend((36 + size).to_le_bytes());
    data.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    data.extend((RATE as u32).to_le_bytes());
    data.extend((RATE as u32 * 2).to_le_bytes());
    data.extend(b"\x02\0\x10\0data");
    data.extend(size.to_le_bytes());
    for s in samples {
        data.extend(s.to_le_bytes())
    }
    data
}
pub fn play(p: &Page, id: u16) -> &'static str {
    if !stop() {
        return "재생 중지 실패";
    }
    let Some(v) = &p.preview else {
        return "먼저 음악 비교를 하세요.";
    };
    let i = usize::from(matches!(id, 56 | 59));
    let t = if id >= 58 { v.start[i] * RATE / 10 } else { 0 };
    let samples = &v.pcm[i];
    if t >= samples.len() {
        return "재생 구간 없음";
    }
    let data = wave(&samples[t..samples.len().min(t + RATE * 12)]);
    PLAYING.with_borrow_mut(|buf| {
        *buf = Some(data);
        if unsafe { PlaySoundW(buf.as_ref().unwrap().as_ptr().cast(), 0, 7) } == 0 {
            "재생 장치를 확인하세요."
        } else if i == 0 {
            "A 듣기 · 최대 12초"
        } else {
            "B 듣기 · 최대 12초"
        }
    })
}
#[test]
fn preview_header() {
    let w = wave(&[0, 1234, -5]);
    assert_eq!(w.len(), 50);
    assert_eq!(w[40], 6);
}
