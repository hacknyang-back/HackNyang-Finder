//! 이름 검색 문법과 제한된 평문 디코딩.

use crate::scan::Entry;
use windows_sys::Win32::Globalization::{
    MB_ERR_INVALID_CHARS, MultiByteToWideChar, NormalizationC, NormalizeString,
};

pub fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    let w: Vec<_> = s.encode_utf16().collect();
    let mut out = vec![0; w.len() * 3 + 2];
    let n = unsafe {
        NormalizeString(
            NormalizationC,
            w.as_ptr(),
            w.len() as _,
            out.as_mut_ptr(),
            out.len() as _,
        )
    };
    if n > 0 {
        String::from_utf16_lossy(&out[..n as usize]).to_lowercase()
    } else {
        s.to_lowercase()
    }
}

const INITIALS: &str = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
pub fn initials(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '가'..='힣' => INITIALS.chars().nth((c as usize - 0xac00) / 588).unwrap(),
            'ᄀ'..='ᄒ' => INITIALS.chars().nth(c as usize - 0x1100).unwrap(),
            _ => c,
        })
        .collect()
}

enum Term {
    Name(String, bool),
    Path(String),
    Ext(Vec<String>),
    Size(char, u64),
    Since(u64),
    Text(bool, String),
    Taken(String),
    Device(String),
    Analysed,
    Tag(String),
    Status(String),
    Glob(Vec<String>),
}

#[derive(Default)]
pub struct Query(Vec<(bool, Term)>);
pub fn bytes(s: &str) -> Result<u64, String> {
    let at = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let factor = match s[at..].to_ascii_lowercase().as_str() {
        "" | "b" => 1,
        "kib" => 1024,
        "mib" => 1 << 20,
        "gib" => 1 << 30,
        "tib" => 1 << 40,
        _ => return Err("단위를 확인하세요. 예) size:>500MiB".into()),
    };
    s[..at]
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(factor))
        .ok_or("크기 예) 100MiB".into())
}

impl Query {
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut parts = vec![];
        let (mut word, mut quote) = (String::new(), false);
        for c in fold(s).chars().chain([' ']) {
            if c == '"' {
                quote = !quote
            } else if c.is_whitespace() && !quote {
                if !word.is_empty() {
                    parts.push(std::mem::take(&mut word));
                }
            } else {
                word.push(c)
            }
        }
        if quote {
            return Err("닫는 따옴표가 필요합니다. 예) \"강의 자료\"".into());
        }
        let mut q = Self::default();
        for part in parts {
            let neg = part.starts_with('-');
            let p = part.strip_prefix('-').unwrap_or(&part);
            let t = if let Some((k, v)) = p.split_once(':') {
                if v.is_empty() {
                    return Err("조건을 입력하세요. 예) ext:hwp,pdf".into());
                }
                match k {
                    "ext" => {
                        let ex: Vec<_> = v.split(',').map(String::from).collect();
                        if ex.iter().any(String::is_empty) {
                            return Err("확장자 예) ext:txt,hwp".into());
                        }
                        Term::Ext(ex)
                    }
                    "본문" | "제목" => Term::Text(k == "제목", v.into()),
                    "분석" if v == "사진" => Term::Analysed,
                    "기기" => Term::Device(v.into()),
                    "촬영일" => {
                        let full = match v.len() {
                            4 => format!("{v}-01-01"),
                            7 => format!("{v}-01"),
                            _ => v.to_owned(),
                        };
                        if !matches!(v, "미상" | "충돌")
                            && crate::visual::day(&full.replace('-', "")).as_deref() != Some(&full)
                        {
                            return Err("촬영일 예) 2025, 2025-03, 2025-03-01, 미상, 충돌".into());
                        }
                        Term::Taken(v.into())
                    }
                    "태그" | "tag" => Term::Tag(v.into()),
                    "분류"
                        if matches!(
                            v,
                            "검토끝" | "미검토" | "캡처" | "사진" | "교재" | "미분류" | "보호"
                        ) =>
                    {
                        Term::Status(v.into())
                    }
                    "path" => Term::Path(v.into()),
                    "size" => {
                        let op = v.chars().next().unwrap();
                        if !matches!(op, '<' | '>' | '=') {
                            return Err("비교 예) size:>500MiB".into());
                        }
                        Term::Size(op, bytes(&v[1..])?)
                    }
                    "modified" | "수정일" => {
                        let days = v
                            .trim_start_matches("최근")
                            .strip_suffix(['d', '일'])
                            .and_then(|x| x.parse::<u64>().ok())
                            .filter(|n| *n <= 365000)
                            .ok_or("날짜 예) 수정일:최근30일")?;
                        Term::Since(crate::scan::now().saturating_sub(days * 86400))
                    }
                    _ => return Err("알 수 없는 조건입니다. 예) path:\"강의 자료\"".into()),
                }
            } else if p.contains('*') {
                Term::Glob(p.split('*').map(String::from).collect())
            } else {
                let key = initials(p);
                let cho = !p.is_empty()
                    && p.chars()
                        .all(|c| INITIALS.contains(c) || ('ᄀ'..='ᄒ').contains(&c));
                Term::Name(if cho { key } else { p.into() }, cho)
            };
            q.0.push((neg, t))
        }
        Ok(q)
    }
    #[cfg(test)]
    pub fn matches(&self, r: &Entry) -> bool {
        static EMPTY: std::sync::OnceLock<crate::model::View> = std::sync::OnceLock::new();
        self.with_view(r, EMPTY.get_or_init(Default::default))
    }
    pub fn needs_text(&self) -> bool {
        self.0.iter().any(|(_, t)| matches!(t, Term::Text(..)))
    }
    pub fn needs_photo(&self) -> bool {
        self.0
            .iter()
            .any(|(_, t)| matches!(t, Term::Taken(_) | Term::Device(_) | Term::Analysed))
    }
    pub fn with_view(&self, r: &Entry, view: &crate::model::View) -> bool {
        match self.0.as_slice() {
            [] => return true,
            [(neg, Term::Name(s, cho))] => {
                return *neg
                    != if *cho {
                        r.cho.contains(s)
                    } else {
                        r.name.contains(s)
                    };
            }
            [(neg, Term::Ext(ext))] => return *neg != ext.contains(&r.ext),
            _ => (),
        }
        let book = &view.book;
        use crate::collections::{Key, kind};
        let key = std::cell::OnceCell::new();
        let key = || key.get_or_init(|| Key::from(r));
        self.0.iter().all(|(neg, t)| {
            *neg != match t {
                Term::Name(w, cho) => {
                    if *cho {
                        r.cho.contains(w)
                    } else {
                        r.name.contains(w)
                    }
                }
                Term::Text(title, v) => {
                    let Some(body) = view.texts.get(key()) else {
                        return false;
                    };
                    if *title {
                        body.lines().next().is_some_and(|s| s.contains(v))
                    } else {
                        body.contains(v)
                    }
                }
                Term::Analysed => view.photos.contains_key(key()),
                Term::Taken(v) => {
                    let Some(info) = view.photos.get(key()) else {
                        return false;
                    };
                    match v.as_str() {
                        "충돌" => info.conflict,
                        "미상" => info.taken.is_empty(),
                        _ if info.conflict || info.taken.is_empty() => return false,
                        _ => info.taken.starts_with(v),
                    }
                }
                Term::Device(v) => {
                    let Some(info) = view.photos.get(key()).filter(|p| !p.device.is_empty()) else {
                        return false;
                    };
                    fold(&info.device).contains(v)
                }
                Term::Tag(t) => {
                    !r.sensitive() && book.tags.get(key()).is_some_and(|tags| tags.contains(t))
                }
                Term::Status(s) => match s.as_str() {
                    "검토끝" => book.reviewed.contains(key()),
                    "미검토" => !book.reviewed.contains(key()),
                    "캡처" => kind(r) == "화면 캡처 후보",
                    "사진" => matches!(kind(r), "사진 후보" | "화면 캡처 후보"),
                    "교재" => kind(r) == "교재 후보",
                    "보호" => r.role == crate::scan::Role::Protect,
                    "미분류" => !book.tags.contains_key(key()),
                    _ => false,
                },
                Term::Ext(xs) => xs.contains(&r.ext),
                Term::Path(w) => r.key.contains(w),
                Term::Size(op, n) => match op {
                    '>' => r.meta.size > *n,
                    '<' => r.meta.size < *n,
                    _ => r.meta.size == *n,
                },
                Term::Since(n) => r.meta.seconds() >= *n,
                Term::Glob(xs) => {
                    let Some(mut rest) = r.name.strip_prefix(&xs[0]) else {
                        return false;
                    };
                    for x in &xs[1..xs.len() - 1] {
                        let Some((_, tail)) = rest.split_once(x) else {
                            return false;
                        };
                        rest = tail
                    }
                    rest.ends_with(xs.last().unwrap())
                }
            }
        })
    }
}

/// 깨진 글자가 섞여 있어도 읽히는 만큼 읽는 CP949.
pub fn korean(b: &[u8]) -> String {
    if b.is_empty() {
        return String::new();
    }
    let mut out = vec![0; b.len()];
    let n = unsafe {
        MultiByteToWideChar(
            949,
            0,
            b.as_ptr(),
            b.len() as _,
            out.as_mut_ptr(),
            out.len() as _,
        )
    };
    String::from_utf16_lossy(&out[..n.max(0) as usize])
}

pub fn decode(b: &[u8]) -> Result<String, &'static str> {
    let mut text = if b.starts_with(&[255, 254]) || b.starts_with(&[254, 255]) {
        if !b.len().is_multiple_of(2) {
            return Err("문자 해독 실패");
        }
        let units: Vec<_> = b[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|x| {
                if b[0] == 255 {
                    u16::from_le_bytes([x[0], x[1]])
                } else {
                    u16::from_be_bytes([x[0], x[1]])
                }
            })
            .collect();
        String::from_utf16(&units).map_err(|_| "문자 해독 실패")?
    } else if b.contains(&0) {
        return Err("바이너리");
    } else if let Ok(s) = std::str::from_utf8(b) {
        s.to_string()
    } else {
        let mut out = vec![0; b.len()];
        let n = unsafe {
            MultiByteToWideChar(
                949,
                MB_ERR_INVALID_CHARS,
                b.as_ptr(),
                b.len() as _,
                out.as_mut_ptr(),
                out.len() as _,
            )
        };
        if n <= 0 {
            return Err("문자 해독 실패");
        }
        String::from_utf16_lossy(&out[..n as usize])
    };
    if text.chars().any(|c| c.is_control() && !c.is_whitespace()) {
        return Err("바이너리");
    }
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn s01_composed_text_is_literal() {
        let r = Entry::new(
            r"C:\교재\도커.txt".into(),
            Default::default(),
            Default::default(),
        );
        for (input, found) in [
            ("ㄷ", true),
            ("도", true),
            ("돜", false),
            ("도커", true),
            ("다카", false),
            ("ㄷㅋ", true),
        ] {
            assert_eq!(Query::parse(input).unwrap().matches(&r), found, "{input}")
        }
    }
    #[test]
    fn s01_s02() {
        let r = Entry::new(
            r"C:\강의 자료\도커 Windows Server 😺.HWP".into(),
            Default::default(),
            Default::default(),
        );
        for s in [
            "",
            "ㄷㅋ",
            "ᄃᄏ",
            "도",
            "도커 😺",
            "\"windows server\" -백업",
            "ext:pdf,hwp path:\"강의 자료\" size:<2KiB",
            "*.hwp",
        ] {
            assert!(Query::parse(s).unwrap().matches(&r), "{s}")
        }
        for s in ["-ㄷㅋ", "*.mp3", "size:>5GiB", "modified:30d"] {
            assert!(!Query::parse(s).unwrap().matches(&r))
        }
        for s in ["size:>3GB", "modified:30", "ext:", "\"x"] {
            assert!(Query::parse(s).is_err())
        }
        assert_eq!(decode(&[0xb0, 0xa1]), Ok("가".into()));
        assert_eq!(decode(&[255, 254, 0, 172]), Ok("가".into()));
        assert_eq!(decode(b"a\0b"), Err("바이너리"));
        assert!(decode(&[255]).is_err());
    }
}
