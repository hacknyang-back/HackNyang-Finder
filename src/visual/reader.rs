//! 앱은 자식의 응답도 불신한다. 크기와 전체 길이를 대조한 후 픽셀을 사용한다.
use super::*;
use std::io::{Read, Write};
const MAX_AREA: usize = 9_000_000;
const INFO: usize = 18;
const BAD: &str = "그림의 일부가 잘렸거나 데이터가 손상됐습니다.";
const LARGE: &str = "그림이 너무 큽니다. 900만 픽셀, 한 변 16384까지 읽습니다.";
const VIDEO: &str =
    "영상 표본을 읽지 못했습니다. Windows 미디어 기능과 MP4 형식, 길이를 확인하세요.";
unsafe extern "C" {
    fn finder_image(
        data: *const u8,
        size: u32,
        png: i32,
        pixels: *mut u8,
        capacity: u32,
        info: *mut u32,
    ) -> i32;
    #[cfg(feature = "video")]
    fn finder_video(
        data: *const u8,
        size: u32,
        pixels: *mut u8,
        capacity: u32,
        info: *mut u32,
        audio: *mut i16,
        samples: u32,
    ) -> u32;
}
fn be(b: &[u8]) -> usize {
    u32::from_be_bytes(b[..4].try_into().unwrap()) as usize
}
fn dimensions(w: usize, h: usize) -> bool {
    w > 0 && h > 0 && w <= 16384 && h <= 16384 && w * h <= MAX_AREA
}
fn orientation(data: &[u8]) -> Result<u32, &'static str> {
    if data.len() < 8 {
        return Err(BAD);
    }
    let le = match &data[..4] {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return Err(BAD),
    };
    let word = |b: &[u8]| {
        let a = b[..2].try_into().unwrap();
        if le {
            u16::from_le_bytes(a)
        } else {
            u16::from_be_bytes(a)
        }
    };
    let long = |b: &[u8]| {
        let a = b[..4].try_into().unwrap();
        if le {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        }
    };
    let offset = long(&data[4..]) as usize;
    if offset < 8 || offset > data.len() - 2 {
        return Err(BAD);
    }
    let count = word(&data[offset..]) as usize;
    if count > 4096 || offset + 6 + count * 12 > data.len() {
        return Err(BAD);
    }
    let mut result = None;
    for e in data[offset + 2..].as_chunks::<12>().0.iter().take(count) {
        if word(e) == 274 {
            let value = word(&e[8..]);
            if result.is_some()
                || word(&e[2..]) != 3
                || long(&e[4..]) != 1
                || !(1..=8).contains(&value)
            {
                return Err(BAD);
            }
            result = Some(value as u32);
        }
    }
    Ok(result.unwrap_or(1))
}
// 외부 데이터 참조가 없는 로컬 MP4만 미디어 엔진으로 넘긴다.
#[cfg(feature = "video")]
fn local_mp4(mut b: &[u8], level: usize, budget: &mut usize) -> Result<usize, &'static str> {
    let mut refs = 0;
    while !b.is_empty() {
        if *budget == 0 || b.len() < 8 {
            return Err(VIDEO);
        }
        *budget -= 1;
        let (header, size) = match be(b) {
            0 => (8, b.len()),
            1 if b.len() >= 16 => (
                16,
                u64::from_be_bytes(b[8..16].try_into().unwrap()) as usize,
            ),
            n => (8, n),
        };
        if size < header || size > b.len() {
            return Err(VIDEO);
        }
        let data = &b[header..size];
        match &b[4..8] {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"dinf" => {
                if level >= 5 {
                    return Err(VIDEO);
                }
                let found = local_mp4(data, level + 1, budget)?;
                if &b[4..8] == b"trak" && found != 1 {
                    return Err(VIDEO);
                }
                refs += found;
            }
            b"dref" => {
                if level != 5 || data != b"\0\0\0\0\0\0\0\x01\0\0\0\x0curl \0\0\0\x01" {
                    return Err("외부 파일을 참조하거나 지원하지 않는 영상입니다.");
                }
                refs += 1;
            }
            b"moof" | b"rmra" | b"cmov" => return Err(VIDEO),
            _ => (),
        }
        b = &b[size..];
    }
    Ok(refs)
}
fn png(mut b: &[u8]) -> Result<u32, &'static str> {
    b = b.strip_prefix(b"\x89PNG\r\n\x1a\n").ok_or(BAD)?;
    let mut pixels = false;
    let mut rotation = None;
    for i in 0..8192 {
        if b.len() < 12 {
            return Err(BAD);
        }
        let n = be(b);
        if n > b.len() - 12 || crc32fast::hash(&b[4..8 + n]) as usize != be(&b[n + 8..]) {
            return Err(BAD);
        }
        match &b[4..8] {
            b"IHDR" if i == 0 && n == 13 => {
                if !dimensions(be(&b[8..]), be(&b[12..])) {
                    return Err(LARGE);
                }
                if b[16] > 8 {
                    return Err("16비트 PNG는 정밀도 손실을 막기 위해 제외합니다.");
                }
            }
            _ if i == 0 => return Err(BAD),
            b"IHDR" => return Err(BAD),
            b"acTL" => return Err("움직이는 PNG는 지원하지 않습니다."),
            b"eXIf" if rotation.is_none() => rotation = Some(orientation(&b[8..n + 8])?),
            b"eXIf" => return Err(BAD),
            b"IDAT" => pixels = true,
            b"IEND" if n == 0 && b.len() == 12 && pixels => return Ok(rotation.unwrap_or(1)),
            b"IEND" => return Err(BAD),
            _ => (),
        }
        b = &b[12 + n..];
    }
    Err(BAD)
}
type Decoded = ([u32; INFO], Vec<u8>, Vec<i16>);
fn decode(input: &[u8], kind: &str) -> Result<Decoded, &'static str> {
    let mut info = [0; INFO];
    if kind.starts_with("mp4") {
        #[cfg(not(feature = "video"))]
        return Err("영상 비교가 빠진 빌드입니다.");
        #[cfg(feature = "video")]
        {
            if input.len() < 16
                || &input[4..8] != b"ftyp"
                || be(input) > input.len()
                || be(input) < 16
            {
                return Err(VIDEO);
            }
            if local_mp4(input, 0, &mut 100000)? == 0 {
                return Err(VIDEO);
            }
            let mut out = vec![0; 512 * 512 * 4 * 12];
            let mut pcm = vec![0; if kind == "mp4-audio" { 11025 * 600 } else { 0 }];
            // 크기가 고정된 메모리는 동기 호출 동안만 빌려 준다.
            let n = unsafe {
                finder_video(
                    input.as_ptr(),
                    input.len() as _,
                    out.as_mut_ptr(),
                    out.len() as _,
                    info.as_mut_ptr(),
                    pcm.as_mut_ptr(),
                    pcm.len() as _,
                )
            };
            if n != 12 || info[0] > 512 || info[1] > 512 || info[17] as usize > pcm.len() {
                return Err(VIDEO);
            }
            out.truncate(info[0] as usize * info[1] as usize * 48);
            pcm.truncate(info[17] as usize);
            return Ok((info, out, pcm));
        }
    }
    let preview = kind.starts_with("thumb-");
    let kind = kind.strip_prefix("thumb-").unwrap_or(kind);
    let is_png = kind == "png";
    let rotation = if is_png {
        png(input)?
    } else if !matches!(kind, "jpg" | "jpeg")
        || !input.starts_with(&[255, 216, 255])
        || !input.ends_with(&[255, 217])
    {
        return Err(BAD);
    } else {
        1
    };
    let mut pixels = vec![0; if preview { 256 * 256 * 4 } else { MAX_AREA * 4 }];
    let status = unsafe {
        finder_image(
            input.as_ptr(),
            input.len() as _,
            i32::from(is_png) + 2 * i32::from(preview),
            pixels.as_mut_ptr(),
            pixels.len() as _,
            info.as_mut_ptr(),
        )
    };
    if status < 0 && preview {
        return Err("축소 해독 미지원 또는 5천만 픽셀 한도 초과");
    }
    if status < 0 {
        return Err(LARGE);
    }
    if status != 1 || !dimensions(info[0] as usize, info[1] as usize) {
        return Err(BAD);
    }
    if is_png {
        info[2] = rotation;
    }
    pixels.truncate(info[0] as usize * info[1] as usize * 4);
    Ok((info, pixels, vec![]))
}
pub fn child(kind: &str) {
    let mut data = vec![];
    if std::io::stdin()
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data)
        .is_err()
        || data.len() > LIMIT
    {
        return;
    }
    let mut w = std::io::BufWriter::new(std::io::stdout().lock());
    match decode(&data, kind) {
        Err(s) => {
            let _ = w.write_all(&[0]);
            let _ = w.write_all(s.as_bytes());
        }
        Ok((info, buf, audio)) => {
            let _ = w.write_all(&[1]);
            for i in info {
                let _ = w.write_all(&i.to_le_bytes());
            }
            let _ = w.write_all(&buf);
            for s in audio {
                if w.write_all(&s.to_le_bytes()).is_err() {
                    break;
                }
            }
        }
    }
}
fn orient(mut frame: Frame, o: u32) -> Frame {
    if o == 1 {
        return frame;
    }
    let (w, h) = (frame.w, frame.h);
    let mut out = vec![0; frame.p.len()];
    if o >= 5 {
        std::mem::swap(&mut frame.w, &mut frame.h)
    }
    for y in 0..h {
        for x in 0..w {
            let (a, b) = match o {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (h - 1 - y, x),
                7 => (h - 1 - y, w - 1 - x),
                _ => (y, w - 1 - x),
            };
            out[b * frame.w + a] = frame.p[y * w + x]
        }
    }
    frame.p = out;
    frame
}
pub(super) fn unpack(bytes: &[u8], video: bool) -> Result<Media, String> {
    let Some((&ok, buf)) = bytes.split_first() else {
        return Err(BAD.into());
    };
    if ok == 0 && buf.len() < 512 {
        return Err(String::from_utf8_lossy(buf).into_owned());
    }
    let (head, body) = buf.split_at_checked(INFO * 4).ok_or(BAD)?;
    let mut fields = head
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&a| u32::from_le_bytes(a));
    let info: [u32; INFO] = std::array::from_fn(|_| fields.next().unwrap());
    let [w, h] = [info[0] as usize, info[1] as usize];
    let count = if video { 12 } else { 1 };
    let samples = info[17] as usize;
    if ok != 1
        || !dimensions(w, h)
        || samples > 11025 * 600
        || body.len() != w * h * 4 * count + samples * 2
    {
        return Err(BAD.into());
    }
    if video {
        if w > 512
            || h > 512
            || !(1000..=3600000).contains(&info[2])
            || !dimensions(info[3] as usize, info[4] as usize)
            || info[5..17].windows(2).any(|p| p[0] >= p[1])
            || info[16] > info[2]
        {
            return Err(VIDEO.into());
        }
    } else if !(1..=8).contains(&info[2]) || samples != 0 {
        return Err(BAD.into());
    }
    let (pixels, pcm) = body.split_at(w * h * 4 * count);
    let frames = pixels
        .chunks_exact(w * h * 4)
        .map(|bytes| {
            let p = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(u32::from_le_bytes)
                .collect();
            orient(Frame { p, w, h }, if video { 1 } else { info[2] })
        })
        .collect();
    Ok(Media {
        frames,
        info,
        audio: pcm
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(i16::from_le_bytes)
            .collect(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exif_bounds() {
        let le = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let be = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        for data in [le, be] {
            assert_eq!(orientation(data), Ok(6));
            for i in 0..data.len() {
                assert!(orientation(&data[..i]).is_err())
            }
        }
    }
    #[test]
    fn rotation() {
        let f = || Frame {
            p: vec![1, 2, 3, 4, 5, 6],
            w: 3,
            h: 2,
        };
        for (n, want) in [
            [1, 2, 3, 4, 5, 6],
            [3, 2, 1, 6, 5, 4],
            [6, 5, 4, 3, 2, 1],
            [4, 5, 6, 1, 2, 3],
            [1, 4, 2, 5, 3, 6],
            [4, 1, 5, 2, 6, 3],
            [6, 3, 5, 2, 4, 1],
            [3, 6, 2, 5, 1, 4],
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(orient(f(), n as u32 + 1).p, want)
        }
    }
    #[test]
    fn invalid_reply() {
        for n in 0..100 {
            assert!(unpack(&vec![1; n], true).is_err())
        }
        let mut b = vec![1; 77];
        b[1..].fill(0);
        b[1] = 1;
        b[5] = 1;
        b[9] = 1;
        assert!(unpack(&b, false).is_ok());
        b[9] = 9;
        assert!(unpack(&b, false).is_err());
    }
}
