//! 화면에 쓰는 말. 날짜, 크기, 안내 문장.
use crate::{engine::Status, find::TICKS, list::State};
use windows_sys::Win32::{Foundation::*, System::Time::*};

fn local(t: i64) -> SYSTEMTIME {
    let f = FILETIME {
        dwLowDateTime: t as u32,
        dwHighDateTime: (t >> 32) as u32,
    };
    let (mut utc, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&f, &mut utc);
        SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut out);
    }
    out
}
/// 1601년부터 센 지역 날짜. 어제인지 아닌지만 비교한다.
fn number(s: &SYSTEMTIME) -> i64 {
    let day = SYSTEMTIME {
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
        ..*s
    };
    let mut f = FILETIME::default();
    unsafe {
        SystemTimeToFileTime(&day, &mut f);
    }
    ((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) / (86400 * TICKS)
}
pub fn day(t: i64, now: i64) -> String {
    let (a, b) = (local(t), local(now));
    match number(&b) - number(&a) {
        0 => "오늘".into(),
        1 => "어제".into(),
        // 연초에도 지난달 날짜가 길어지지 않게 한다.
        n if a.wYear == b.wYear || (2..180).contains(&n) => format!("{}월 {}일", a.wMonth, a.wDay),
        _ => format!("{}년 {}월 {}일", a.wYear, a.wMonth, a.wDay),
    }
}
pub fn moment(t: i64, now: i64) -> String {
    let s = local(t);
    format!("{} {:02}:{:02}", day(t, now), s.wHour, s.wMinute)
}
/// 보관함 안의 폴더 이름. 파일 이름에 쓸 수 있는 글자만 쓴다.
pub fn stamp(t: i64) -> String {
    let s = local(t);
    format!(
        "{}-{:02}-{:02} {:02}시 {:02}분",
        s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute
    )
}
pub fn size(n: u64) -> String {
    let (mut v, mut u) = (n as f64, 0);
    while v >= 1024. && u < 4 {
        v /= 1024.;
        u += 1
    }
    let unit = ["B", "KB", "MB", "GB", "TB"][u];
    if u == 0 || v >= 100. {
        format!("{v:.0} {unit}")
    } else {
        format!("{v:.1} {unit}")
    }
}
pub fn many(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',')
        }
        out.push(c)
    }
    out
}

/// 아래쪽 한 줄. 다 됐을 때만 다 된 것처럼 말한다.
pub fn progress(s: &Status, paused: bool) -> String {
    if s.loading {
        return "지난 목록을 여는 중".into();
    }
    if paused {
        return "잠깐 멈췄어요".into();
    }
    if s.walking {
        return if s.files == 0 {
            "읽는 중".into()
        } else {
            format!("다시 확인하는 중 · 파일 {}개", many(s.files))
        };
    }
    if s.done < s.docs {
        let base = format!("문서 {}개 중 {}개 읽음", many(s.docs), many(s.done));
        return if s.rest.is_empty() {
            base
        } else {
            format!("{base} · {}", s.rest)
        };
    }
    format!("파일 {}개", many(s.files))
}
pub fn short(s: State) -> &'static str {
    match s {
        State::Secret => "비밀번호나 열쇠일 수 있음",
        State::Locked => "암호 있음",
        State::Big => "너무 큼",
        State::Broken => "깨짐",
        State::Image => "그림으로만 된 PDF",
        State::Unsupported => "읽을 수 없는 방식",
        State::Empty => "글자 없음",
        State::Read | State::Partial => "읽음",
    }
}
pub fn unread(s: &Status) -> String {
    let n = s.unread.values().sum::<usize>();
    if n == 0 {
        return "못 읽은 문서가 없어요.".into();
    }
    let parts = s
        .unread
        .iter()
        .map(|(k, n)| format!("{} {}", short(*k), many(*n)))
        .collect::<Vec<_>>();
    format!("못 읽은 문서 {}개: {}", many(n), parts.join(", "))
}
/// 받침에 맞는 조사.
pub fn with(word: &str, closed: &'static str, open: &'static str) -> String {
    let end = word.chars().rev().find(|c| c.is_alphanumeric());
    let has = end.is_some_and(|c| ('가'..='힣').contains(&c) && (c as u32 - 0xac00) % 28 > 0);
    format!("{word}{}", if has { closed } else { open })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_words() {
        let now = crate::find::now();
        assert_eq!(day(now, now), "오늘");
        assert_eq!(day(now - 86400 * TICKS, now), "어제");
        assert!(day(now - 800 * 86400 * TICKS, now).contains('년'));
        assert_eq!(size(4_404_019), "4.2 MB");
        assert_eq!(size(12), "12 B");
        assert_eq!(many(1234567), "1,234,567");
        assert_eq!(with("문서", "과", "와"), "문서와");
        assert_eq!(with("바탕화면", "과", "와"), "바탕화면과");
        let mut s = Status {
            docs: 812,
            done: 340,
            files: 5,
            ..Default::default()
        };
        assert_eq!(progress(&s, false), "문서 812개 중 340개 읽음");
        s.unread.insert(State::Locked, 3);
        s.unread.insert(State::Big, 2);
        assert_eq!(unread(&s), "못 읽은 문서 5개: 암호 있음 3, 너무 큼 2");
    }
}
