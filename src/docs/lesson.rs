//! 로컬 교재의 직접 참조만 읽는다. 주소로 파일을 열거나 웹 요청을 보내지 않는다.
use crate::{
    model::{Line, Page},
    query::decode,
    scan::*,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};
const BAD: &str = "해석 못함";
const SKIP: &str = "안전상 제외";
const EXT: &str = "외부 의존";
#[derive(Default)]
struct Parsed {
    links: Vec<String>,
    text: String,
    unknown: usize,
}
impl Parsed {
    fn add(&mut self, s: &str) -> Result<(), &'static str> {
        if self.links.len() >= 512 || s.len() > 2048 {
            return Err("직접 참조 512개 또는 주소 길이 제한 초과");
        }
        if !s.starts_with('#') {
            self.links.push(s.into())
        }
        Ok(())
    }
}
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices().take(8192) {
        if Some(c) == quote {
            quote = None
        } else if quote.is_none() {
            match c {
                '\'' | '"' => quote = Some(c),
                '>' => return Some(i),
                '<' => return None,
                _ => (),
            }
        }
    }
    None
}
fn attrs(mut s: &str) -> Option<BTreeMap<String, String>> {
    let mut fields = BTreeMap::new();
    for _ in 0..64 {
        s = s.trim_start();
        if s.is_empty() || s == "/" {
            return Some(fields);
        }
        let n = s
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(s.len());
        if n == 0 {
            return None;
        }
        let k = s[..n].to_ascii_lowercase();
        s = s[n..].trim_start();
        let mut value = "";
        if let Some(after) = s.strip_prefix('=') {
            s = after.trim_start();
            if s.starts_with(['"', '\'']) {
                let q = s.as_bytes()[0] as char;
                (value, s) = s[1..].split_once(q)?;
            } else {
                let end = s.find(char::is_whitespace).unwrap_or(s.len());
                value = &s[..end];
                s = &s[end..]
            }
        }
        if fields.insert(k, value.into()).is_some() {
            return None;
        }
    }
    None
}
fn html(s: &str) -> Result<Parsed, &'static str> {
    let mut out = Parsed::default();
    let lower = s.to_ascii_lowercase();
    let mut at = 0;
    for _ in 0..50000 {
        let Some(delta) = s[at..].find('<') else {
            out.text += &s[at..];
            return Ok(out);
        };
        let start = at + delta;
        out.text += &s[at..start];
        out.text.push('\n');
        if s[start..].starts_with("<!--") {
            at = start + 4 + s[start + 4..].find("-->").ok_or(BAD)? + 3;
            continue;
        }
        let rest = &s[start + 1..];
        let n = tag_end(rest).ok_or(BAD)?;
        let tag = &rest[..n];
        at = start + n + 2;
        let end = tag
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(tag.len());
        let key = tag[..end].to_ascii_lowercase();
        match key.as_str() {
            "base" => return Err("base 주소가 있어 상대 참조를 확인하지 않았어요."),
            "style" | "script" | "pre" | "code" | "textarea" | "template" | "title" => {
                let close = format!("</{key}>");
                at += lower[at..].find(&close).ok_or(BAD)? + close.len();
                if matches!(key.as_str(), "script" | "style" | "template") {
                    out.unknown += 1
                }
            }
            "img" | "a" | "link" => {
                let Some(a) = attrs(&tag[end..]) else {
                    out.unknown += 1;
                    continue;
                };
                if key == "link"
                    && !a.get("rel").is_some_and(|s| {
                        s.split_whitespace()
                            .any(|x| x.eq_ignore_ascii_case("stylesheet"))
                    })
                {
                    out.unknown += 1;
                    continue;
                }
                if let Some(addr) = a.get(if key == "img" { "src" } else { "href" }) {
                    out.add(addr)?
                } else {
                    out.unknown += 1
                }
                if a.contains_key("srcset") {
                    out.unknown += 1
                }
            }
            "iframe" | "object" | "embed" | "source" => out.unknown += 1,
            _ => (),
        }
    }
    Err("태그 수 제한 초과")
}
fn markdown(s: &str) -> Result<Parsed, &'static str> {
    let mut out = Parsed::default();
    let mut fence = None;
    let mut comment = false;
    for line in s.lines() {
        let mut rest = line.trim_start();
        if let Some(mark) = fence {
            if rest.starts_with(mark) {
                fence = None
            }
            continue;
        }
        if rest.starts_with("~~~") || rest.starts_with("\x60\x60\x60") {
            fence = Some(&rest[..3]);
            continue;
        }
        if line.starts_with("    ") || line.starts_with('\t') {
            continue;
        }
        while !rest.is_empty() {
            if comment {
                if let Some((_, tail)) = rest.split_once("-->") {
                    rest = tail;
                    comment = false;
                    continue;
                }
                break;
            }
            if let Some(s) = rest.strip_prefix("<!--") {
                comment = true;
                rest = s;
                continue;
            }
            if rest.starts_with('\x60') {
                let n = rest.bytes().take_while(|b| *b == 96).count();
                let Some((_, tail)) = rest[n..].split_once(&rest[..n]) else {
                    out.unknown += 1;
                    break;
                };
                rest = tail;
                continue;
            }
            if rest.starts_with('<') {
                out.unknown += 1;
                break;
            }
            if let Some(s) = rest.strip_prefix('[')
                && let Some((_, after)) = s.split_once("](")
            {
                let Some((addr, tail)) = after.split_once(')') else {
                    out.unknown += 1;
                    break;
                };
                if addr.contains('(') {
                    out.unknown += 1
                } else {
                    out.add(addr.trim().trim_start_matches('<').trim_end_matches('>'))?
                }
                rest = tail;
                continue;
            }
            let ch = rest.chars().next().unwrap();
            rest = &rest[ch.len_utf8()..];
            if ch == '\\' && !rest.is_empty() {
                rest = &rest[rest.chars().next().unwrap().len_utf8()..]
            }
        }
    }
    if fence.is_some() || comment {
        out.unknown += 1
    }
    Ok(out)
}
pub(super) fn static_text(s: &str) -> Result<String, &'static str> {
    Ok(html(s)?.text)
}
fn target(raw: &str) -> Result<PathBuf, &'static str> {
    let raw = raw.trim();
    if raw.starts_with("//")
        || raw.to_ascii_lowercase().starts_with("https://")
        || raw.to_ascii_lowercase().starts_with("http://")
    {
        return Err(EXT);
    }
    let s = raw.split(['#', '?']).next().ok_or(BAD)?;
    let mut bytes = vec![];
    let mut iter = s.bytes();
    while let Some(b) = iter.next() {
        if b == b'%' {
            let mut digit = || (iter.next().ok_or(BAD)? as char).to_digit(16).ok_or(BAD);
            let v = (digit()? * 16 + digit()?) as u8;
            if matches!(v, b'%' | b'/' | b'\\' | b'?' | b'#') {
                return Err(SKIP);
            }
            bytes.push(v)
        } else {
            bytes.push(b)
        }
    }
    let name = std::str::from_utf8(&bytes).map_err(|_| BAD)?;
    if name.contains([':', '\\', '<', '>', '"', '|', '*', '&'])
        || name.chars().any(char::is_control)
    {
        return Err(SKIP);
    }
    let mut result = PathBuf::new();
    for part in name.split('/') {
        if part == "." {
            continue;
        }
        let device = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        if part.is_empty()
            || part.ends_with([' ', '.'])
            || matches!(
                device.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
            || ["COM", "LPT"].iter().any(|prefix| {
                device
                    .strip_prefix(prefix)
                    .is_some_and(|n| n.chars().count() == 1 && n.chars().all(char::is_numeric))
            })
        {
            return Err(SKIP);
        }
        result.push(part)
    }
    if result.as_os_str().is_empty() {
        return Err(BAD);
    }
    Ok(result)
}
// 직접 연결만 반환한다. 외부 주소나 쿼리는 기록에 넣지 않는다.
pub(crate) fn links(ext: &str, bytes: &[u8]) -> Result<(Vec<PathBuf>, usize), String> {
    let s = decode(bytes)?;
    let parsed = if ext == "md" { markdown(&s) } else { html(&s) }?;
    let mut links = vec![];
    let mut unknown = parsed.unknown;
    for raw in parsed.links {
        match target(&raw) {
            Ok(p) => links.push(p),
            Err(EXT) => unknown += 1,
            Err(_) => {
                return Err("절대·상위·불명확한 참조가 있어요. 교재를 확인하거나 빼세요.".into());
            }
        }
    }
    Ok((links, unknown))
}
pub fn check(
    p: &mut Page,
    ids: &[usize],
    roots: &Roots,
    rep: &Report,
    c: &Control,
) -> Result<(), String> {
    let [i] = ids else {
        return Err("교재를 한 개 선택하세요.".into());
    };
    let r = &p.rows[*i];
    if !matches!(r.ext.as_str(), "md" | "htm" | "html") || r.meta.links != 1 {
        return Err("단일 경로인 HTML 또는 Markdown만 확인할 수 있어요.".into());
    }
    let input = super::worker::load(r, c, 2 << 20)?;
    let text = decode(&input)?;
    let parsed = if r.ext == "md" {
        markdown(&text)
    } else {
        html(&text)
    }?;
    let map = p
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| (&r.path, i))
        .collect::<BTreeMap<_, _>>();
    let mut counts = [0usize; 6];
    counts[5] = parsed.unknown;
    let mut shown = BTreeSet::new();
    p.items.push(Line {
        index: Some(*i),
        kind: "교재".into(),
        size: r.meta.size,
        ..Default::default()
    });
    let base = r.path.parent().ok_or(BAD)?;
    let labels = ["확인됨", "찾지 못함", "접근 거부", SKIP, EXT, BAD];
    for raw in &parsed.links {
        if !c.tick(0) {
            return Err("취소".into());
        }
        let mut ix = None;
        let status = match target(raw) {
            Err(EXT) => 4,
            Err(SKIP) => 3,
            Err(_) => 5,
            Ok(part) => {
                let path = base.join(part);
                if role(&path, roots) == Role::Skip || excluded(&path) {
                    3
                } else if let Some(&j) = map.get(&path) {
                    let e = &p.rows[j];
                    if e.sensitive() || e.meta.links != 1 {
                        3
                    } else if e.reader().is_ok() {
                        ix = Some(j);
                        0
                    } else {
                        2
                    }
                } else if rep.issues.contains_key("접근 거부") {
                    2
                } else if rep.issues.contains_key("링크·온라인 전용") {
                    3
                } else if !crate::collections::complete(rep) {
                    5
                } else {
                    1
                }
            }
        };
        counts[status] += 1;
        if status == 4 || status == 3 || !shown.insert(raw) {
            continue;
        }
        p.items.push(Line {
            index: ix,
            title: raw.split(['?', '#']).next().unwrap_or("").into(),
            size: ix.map_or(0, |j| p.rows[j].meta.size),
            kind: labels[status].into(),
            detail: "선택 범위의 직접 참조만 확인합니다. 경로는 고치지 않아요.".into(),
            ..Default::default()
        });
    }
    p.summary = labels
        .iter()
        .zip(counts)
        .map(|(k, n)| format!("{k} {n}"))
        .collect::<Vec<_>>()
        .join(" · ");
    p.note = format!(
        "{}\r\n페이지 실행, CSS 안쪽과 동적 참조는 미확인입니다. 외부 주소에 접속하지 않았어요.\r\n교재와 확인된 파일을 골라 수업 모음에 넣으세요.",
        p.summary
    );
    p.items[0].detail = p.note.clone();
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn f22() {
        let doc=html(r#"<!-- <img src='ghost'> --><script>"<img src='fake'>"</script><img src="사진.png?1"><LINK REL='stylesheet' href='실습.css'><a href=book.pdf>"#).unwrap();
        assert_eq!(doc.links, ["사진.png?1", "실습.css", "book.pdf"]);
        let md =
            markdown("~~~\n[a](bad)\n~~~\n\x60[x](no)\x60 ![y](a%20b.png#ok)\n<!-- [a](bad) -->")
                .unwrap();
        assert_eq!(md.links, ["a%20b.png#ok"]);
        assert_eq!(
            target("%ED%95%9C%EA%B8%80%20a.png?x").unwrap(),
            PathBuf::from("한글 a.png")
        );
    }
    #[test]
    fn f23() {
        for s in [
            "../a",
            "./%2e%2e/x",
            "C:/file",
            "file:alt",
            "%252f",
            "/a",
            "a%00b",
            "\\\\server",
            "CON.txt",
            "https://invalid",
            "%2f",
            "a\\..\\b",
        ] {
            assert!(target(s).is_err(), "{s}")
        }
        assert_eq!(
            target("common/company.jpg").unwrap(),
            PathBuf::from("common").join("company.jpg")
        );
        for bad in ["COM1.txt", "LPT².jpg"] {
            assert!(target(bad).is_err());
        }
        assert!(html("<base href='.'><img src='local'>").is_err());
    }
}
