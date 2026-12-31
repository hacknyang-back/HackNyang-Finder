//! 길이를 먼저 검증한다. 손상된 태그에서 동기 신호를 찾아 건너뛰지 않는다.
use std::ops::Range;
type Result<T> = std::result::Result<T, &'static str>;
const TAG: &str = "ID3 크기·구조 손상 또는 지원하지 않는 태그";
const BAD: &str = "MPEG-1 Layer III 프레임 손상 또는 미지원";
pub const INPUT: usize = 32 << 20;
pub const RATE: usize = 11025;
pub const MAX: usize = RATE * 600;
pub const LABELS: [&str; 5] = ["제목", "아티스트", "앨범", "트랙", "앨범 그림"];
#[derive(Debug)]
pub struct Track {
    pub tags: [String; 5],
    pub art: Vec<Range<usize>>,
    pub audio: Range<usize>,
    pub hz: usize,
    pub seconds: f64,
    pub kbps: usize,
    pub encoding: &'static str,
}
fn size(b: &[u8]) -> Result<usize> {
    if b.iter().any(|n| n & 128 != 0) {
        return Err(TAG);
    }
    Ok(b.iter().fold(0, |v, &n| v * 128 + n as usize))
}
fn legacy(b: &[u8]) -> String {
    let b = b.split(|x| *x == 0).next().unwrap_or_default();
    crate::query::decode(b).unwrap_or_else(|_| b.iter().copied().map(char::from).collect())
}
fn field(data: &[u8]) -> Option<String> {
    let (&codec, b) = data.split_first()?;
    if b.len() > 4096 {
        return None;
    }
    let text = match codec {
        0 => legacy(b),
        1 | 2 if b.len().is_multiple_of(2) => {
            let little = codec == 1 && b.starts_with(&[255, 254]);
            if codec == 1 && !little && !b.starts_with(&[254, 255]) {
                return None;
            }
            let u = b
                .as_chunks::<2>()
                .0
                .iter()
                .skip(usize::from(codec == 1))
                .map(|&a| {
                    if little {
                        u16::from_le_bytes(a)
                    } else {
                        u16::from_be_bytes(a)
                    }
                })
                .collect::<Vec<_>>();
            String::from_utf16(&u).ok()?
        }
        3 => std::str::from_utf8(b).ok()?.to_owned(),
        _ => return None,
    };
    let t = text.trim_matches('\0').trim();
    if t.chars().count() > 256
        || t.chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return None;
    }
    Some(t.to_string())
}
pub fn parse(data: &[u8]) -> Result<Track> {
    if data.len() > INPUT {
        return Err("32MiB 초과");
    }
    let mut tags: [String; 5] = Default::default();
    let mut art = vec![];
    let mut start = 0;
    let mut end = data.len();
    let mut encoding = "태그 없음";
    if data.starts_with(b"ID3") {
        let head = data.get(..10).ok_or(TAG)?;
        let ver = head[3];
        if !matches!(ver, 3 | 4) || head[4] != 0 || head[5] != 0 {
            return Err(TAG);
        }
        encoding = if ver == 3 { "ID3v2.3" } else { "ID3v2.4" };
        start = 10 + size(&head[6..])?;
        if start > data.len() || start > 8 << 20 {
            return Err(TAG);
        }
        let mut pos = 10;
        let mut count = 0;
        while pos < start {
            if data[pos] == 0 {
                if data[pos..start].iter().any(|&n| n != 0) {
                    return Err(TAG);
                }
                break;
            }
            count += 1;
            let h = data[pos..start].get(..10).ok_or(TAG)?;
            if count > 1024
                || h[9] != 0
                || h[8] & (if ver == 3 { 0x1f } else { 0x8f }) != 0
                || !h[..4]
                    .iter()
                    .all(|v| v.is_ascii_uppercase() || v.is_ascii_digit())
            {
                return Err(TAG);
            }
            let n = if ver == 4 {
                size(&h[4..8])?
            } else {
                u32::from_be_bytes(h[4..8].try_into().unwrap()) as usize
            };
            pos += 10;
            if n == 0 || n > start - pos {
                return Err(TAG);
            }
            if let Some(i) = [b"TIT2", b"TPE1", b"TALB", b"TRCK"]
                .iter()
                .position(|id| **id == h[..4])
            {
                if !tags[i].is_empty() {
                    return Err(TAG);
                }
                tags[i] = field(&data[pos..pos + n]).unwrap_or_else(|| "해독 실패".into());
            } else if &h[..4] == b"APIC" {
                // 외부 링크 형식도 열지 않는다. 태그에 든 원시 자료만 대조한다.
                art.push(pos..pos + n);
            }
            pos += n;
        }
    }
    let (mut hz, mut frames, mut pos, mut mono) = (0, 0, start, false);
    while pos < end {
        // TAG는 프레임 경계에서만 꼬리 태그로 인정한다.
        if end - pos == 128 && &data[pos..pos + 3] == b"TAG" {
            end = pos;
            break;
        }
        let h = data[pos..end].get(..4).ok_or(BAD)?;
        let rate = [44100, 48000, 32000, 0][(h[2] >> 2 & 3) as usize];
        let k = [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
        ][(h[2] >> 4) as usize];
        if h[0] != 255 || h[1] & 254 != 250 || rate == 0 || k == 0 || h[3] & 3 == 2 {
            return Err(BAD);
        }
        if frames > 0 && (hz != rate || mono != (h[3] >> 6 == 3)) {
            return Err(BAD);
        }
        hz = rate;
        mono = h[3] >> 6 == 3;
        pos += 144000 * k / hz + usize::from(h[2] >> 1 & 1);
        frames += 1;
        if frames * 1152 > 600 * hz {
            return Err("10분 초과");
        }
    }
    if pos != end || frames < 3 {
        return Err(BAD);
    }
    if end < data.len() {
        encoding = if start == 0 {
            "ID3v1 · 문자 추정"
        } else {
            "ID3v2 + v1"
        };
        for (i, tag) in tags[..3].iter_mut().enumerate() {
            if tag.is_empty() {
                let p = end + 3 + i * 30;
                *tag = field(&[&[0][..], &data[p..p + 30]].concat())
                    .unwrap_or_else(|| "해독 실패".into());
            }
        }
        if tags[3].is_empty() && data[end + 125] == 0 && data[end + 126] != 0 {
            tags[3] = data[end + 126].to_string()
        }
    }
    if !art.is_empty() {
        tags[4] = format!(
            "{}개 · {} B",
            art.len(),
            art.iter().map(Range::len).sum::<usize>()
        )
    }
    for tag in &mut tags {
        if tag.is_empty() {
            *tag = "없음".into()
        }
    }
    let seconds = frames as f64 * 1152.0 / hz as f64;
    Ok(Track {
        tags,
        art,
        audio: start..end,
        hz,
        seconds,
        kbps: ((end - start) as f64 * 0.008 / seconds).round() as usize,
        encoding,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tags() {
        assert_eq!(field(&[1, 255, 254, 0, 172]).unwrap(), "가");
        assert_eq!(field(&[2, 172, 0]).unwrap(), "가");
        assert_eq!(field(&[0, 176, 161]).unwrap(), "가");
        assert!(field(&[1, 255, 254, 0]).is_none());
        assert!(field(&[3, 255]).is_none());
        assert!(parse(b"ID3\x04\0\0\xff\0\0\0").is_err());
    }
    #[test]
    fn tag_inside_last_frame_is_audio() {
        let mut frame = vec![0; 417];
        frame[..4].copy_from_slice(&[255, 251, 144, 0]);
        let mut b = frame.repeat(3);
        let end = b.len();
        b[end - 128..end - 125].copy_from_slice(b"TAG");
        assert_eq!(parse(&b).unwrap().audio.end, end);
        b.extend(b"TAGTitle");
        b.resize(end + 128, 0);
        let t = parse(&b).unwrap();
        assert_eq!(t.tags[0], "Title");
        assert_eq!(t.audio.end, end);
    }
    #[test]
    fn flags_and_large_sizes() {
        for data in [
            b"ID3\x03\0\0\0\0\0\x0bTIT2\0\0\0\x01\x01\0\0",
            b"ID3\x03\0\0\0\0\0\x0bTIT2\xff\xff\xff\xff\0\0\0",
        ] {
            assert_eq!(parse(data).unwrap_err(), TAG)
        }
    }
    #[test]
    fn bounds() {
        let mut frame = vec![0; 417];
        frame[..4].copy_from_slice(&[255, 251, 144, 0]);
        let b = frame.repeat(3);
        assert!(parse(&b).is_ok());
        for n in 0..b.len() {
            assert!(parse(&b[..n]).is_err());
        }
        for i in 0..=255 {
            let mut x = b.clone();
            x[419] = i;
            let _ = parse(&x);
        }
    }
}
