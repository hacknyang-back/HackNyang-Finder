//! 전통적인 xref 표와 직접 길이 스트림을 가진 텍스트 PDF의 제한된 부분집합.
use super::*;
use std::collections::{BTreeMap, HashSet};

const BAD: &str = "PDF 구조 손상 또는 지원하지 않는 구조";
const FONT: &str = "PDF 글꼴 문자표 미지원";
const UNSAFE: &str = "PDF 외부 참조·동작 또는 보호 문서";
fn find(s: &[u8], key: &[u8]) -> Option<usize> {
    s.windows(key.len()).position(|x| x == key)
}
fn number(s: Option<&&str>) -> Result<usize> {
    s.ok_or(BAD)?.parse().map_err(|_| BAD)
}
fn words(s: &str) -> Vec<&str> {
    s.split(|c: char| c.is_ascii_whitespace() || "/<>[]".contains(c))
        .filter(|s| !s.is_empty())
        .collect()
}
fn after<'a>(v: &[&'a str], k: &str) -> Option<&'a str> {
    v.iter()
        .position(|&s| s == k)
        .and_then(|i| v.get(i + 1))
        .copied()
}
struct Object<'a> {
    dict: &'a str,
    stream: Option<&'a [u8]>,
}
type Objects<'a> = BTreeMap<usize, Object<'a>>;
fn objects(b: &[u8]) -> Result<Objects<'_>> {
    if !b.starts_with(b"%PDF-") || !b.trim_ascii_end().ends_with(b"%%EOF") {
        return Err(BAD);
    }
    let start = b.windows(9).rposition(|s| s == b"startxref").ok_or(BAD)?;
    let at = std::str::from_utf8(&b[start + 9..])
        .map_err(|_| BAD)?
        .split_whitespace()
        .next()
        .ok_or(BAD)?
        .parse::<usize>()
        .map_err(|_| BAD)?;
    let tail = b.get(at..start).ok_or(BAD)?;
    let mut lines = tail.split(|&c| c == b'\n');
    if lines.next().ok_or(BAD)?.trim_ascii() != b"xref" {
        return Err(BAD);
    }
    let head = std::str::from_utf8(lines.next().ok_or(BAD)?).map_err(|_| BAD)?;
    let v = words(head);
    let count = number(v.get(1))?;
    if v.first() != Some(&"0") || !(2..=4096).contains(&count) {
        return Err(BAD);
    }
    let mut offsets = vec![];
    for id in 0..count {
        let entry = words(std::str::from_utf8(lines.next().ok_or(BAD)?).map_err(|_| BAD)?);
        if entry.get(2) == Some(&"n") {
            offsets.push((number(entry.first())?, id))
        }
    }
    let trailer = &tail[find(tail, b"trailer").ok_or(BAD)?..];
    if find(trailer, b"/Encrypt").is_some() || find(trailer, b"/Prev").is_some() {
        return Err(UNSAFE);
    }
    offsets.sort();
    offsets.push((at, 0));
    let mut objects = Objects::new();
    for pair in offsets.windows(2) {
        let (off, id) = pair[0];
        let obj = b.get(off..pair[1].0).ok_or(BAD)?.trim_ascii_end();
        let prefix = format!("{id} 0 obj");
        let body = obj
            .strip_prefix(prefix.as_bytes())
            .and_then(|v| v.strip_suffix(b"endobj"))
            .ok_or(BAD)?;
        let split = find(body, b"stream");
        let dict = std::str::from_utf8(&body[..split.unwrap_or(body.len())]).map_err(|_| BAD)?;
        let keys = words(dict);
        if dict.contains('#')
            || keys.iter().any(|s| {
                matches!(
                    *s,
                    "JavaScript"
                        | "JS"
                        | "Launch"
                        | "OpenAction"
                        | "URI"
                        | "GoToR"
                        | "EmbeddedFile"
                        | "XFA"
                        | "Encrypt"
                        | "ObjStm"
                        | "Filespec"
                        | "AA"
                )
            })
        {
            return Err(UNSAFE);
        }
        let stream = if let Some(p) = split {
            let rest = &body[p + 6..];
            let data = rest
                .strip_prefix(b"\r\n")
                .or_else(|| rest.strip_prefix(b"\n"))
                .ok_or(BAD)?;
            let n = after(&keys, "Length")
                .ok_or(BAD)?
                .parse::<usize>()
                .map_err(|_| BAD)?;
            if data.get(n..).ok_or(BAD)?.trim_ascii() != b"endstream" {
                return Err(BAD);
            }
            Some(&data[..n])
        } else {
            None
        };
        objects.insert(id, Object { dict, stream });
    }
    Ok(objects)
}
fn stream(obj: &Object<'_>, budget: &mut usize) -> Result<Vec<u8>> {
    let b = obj.stream.ok_or(BAD)?;
    let out = match after(&words(obj.dict), "Filter") {
        Some("FlateDecode") => inflate(b, *budget, true)?,
        None => b.to_vec(),
        _ => return Err("PDF 스트림 압축 방식 미지원"),
    };
    *budget = budget.checked_sub(out.len()).ok_or(BAD)?;
    Ok(out)
}
fn hex(s: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut high = None;
    for &ch in s.iter().filter(|c| !c.is_ascii_whitespace()) {
        let n = (ch as char).to_digit(16).ok_or(BAD)? as u8;
        if let Some(h) = high.take() {
            out.push(h * 16 + n)
        } else {
            high = Some(n)
        }
    }
    if high.is_some() {
        return Err(BAD);
    }
    Ok(out)
}
fn unicode(b: &[u8]) -> Result<String> {
    if !b.len().is_multiple_of(2) {
        return Err(FONT);
    }
    String::from_utf16(
        &b.as_chunks::<2>()
            .0
            .iter()
            .map(|x| u16::from_be_bytes([x[0], x[1]]))
            .collect::<Vec<_>>(),
    )
    .map_err(|_| FONT)
}
#[derive(Default)]
struct Map {
    width: usize,
    chars: BTreeMap<u32, String>,
}
fn cmap(b: &[u8]) -> Result<Map> {
    let text = std::str::from_utf8(b).map_err(|_| FONT)?;
    let mut mode = 0;
    let mut map = Map::default();
    for line in text.lines() {
        let line = line.trim();
        if line.ends_with("beginbfchar") {
            mode = 1;
            continue;
        }
        if line.ends_with("beginbfrange") {
            mode = 2;
            continue;
        }
        if line.starts_with("endbf") {
            mode = 0;
            continue;
        }
        if mode == 0 || line.is_empty() {
            continue;
        }
        let w = words(line);
        if w.len() != mode + 1 || line.contains('[') {
            return Err(FONT);
        }
        let width = w[0].len() / 2;
        if !matches!(width, 1 | 2) || map.width != 0 && map.width != width {
            return Err(FONT);
        }
        map.width = width;
        let first = u32::from_str_radix(w[0], 16).map_err(|_| FONT)?;
        let last = u32::from_str_radix(w[mode - 1], 16).map_err(|_| FONT)?;
        if first > last || last > 65535 || last - first > 8192 || map.chars.len() > 65536 {
            return Err(FONT);
        }
        let base = hex(w[mode].as_bytes())?;
        if base.len() > 32 {
            return Err(FONT);
        }
        for i in first..=last {
            let s = if mode == 1 {
                unicode(&base)?
            } else {
                let x = u16::from_be_bytes(base.as_slice().try_into().map_err(|_| FONT)?);
                unicode(&x.checked_add((i - first) as u16).ok_or(FONT)?.to_be_bytes())?
            };
            if map.chars.insert(i, s).is_some() {
                return Err(FONT);
            }
        }
    }
    if map.width == 0 {
        return Err(FONT);
    }
    Ok(map)
}
fn decode(raw: &[u8], map: Option<&Map>) -> Result<String> {
    if let Some(map) = map {
        if !raw.len().is_multiple_of(map.width) {
            return Err(FONT);
        }
        let mut out = String::new();
        for code in raw.chunks_exact(map.width) {
            let key = code.iter().fold(0, |n, &c| n * 256 + c as u32);
            out += map.chars.get(&key).ok_or(FONT)?;
            if out.len() > MAX_TEXT {
                return Err(BAD);
            }
        }
        Ok(out)
    } else if raw.starts_with(&[254, 255]) {
        unicode(&raw[2..])
    } else if raw.is_ascii() {
        String::from_utf8(raw.to_vec()).map_err(|_| FONT)
    } else {
        Err(FONT)
    }
}
fn content(b: &[u8], fonts: &BTreeMap<String, Map>, doc: &mut Document) -> Result<()> {
    let mut in_text = false;
    let mut name = String::new();
    let mut font = None;
    let mut pending = String::new();
    let mut text = String::new();
    let mut pos = 0;
    while pos < b.len() {
        let c = b[pos];
        pos += 1;
        if c.is_ascii_whitespace() || matches!(c, b'[' | b']') {
            continue;
        }
        if c == b'%' {
            while pos < b.len() && b[pos] != b'\n' {
                pos += 1
            }
            continue;
        }
        if c == b'<' && b.get(pos) == Some(&b'<') {
            return Err(BAD);
        }
        if c == b'<' || c == b'(' {
            let mut raw = vec![];
            let mut depth = 1;
            while depth > 0 {
                let ch = *b.get(pos).ok_or(BAD)?;
                pos += 1;
                if c == b'<' && ch == b'>' {
                    break;
                }
                if c == b'(' {
                    if ch == b')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    if ch == b'(' {
                        depth += 1;
                        if depth > 32 {
                            return Err(BAD);
                        }
                    }
                    if ch == b'\\' {
                        let esc = *b.get(pos).ok_or(BAD)?;
                        pos += 1;
                        raw.push(match esc {
                            b'n' => 10,
                            b'r' => 13,
                            b't' => 9,
                            b'(' | b')' | b'\\' => esc,
                            _ => return Err(BAD),
                        });
                        continue;
                    }
                }
                raw.push(ch)
            }
            if in_text {
                if c == b'<' {
                    raw = hex(&raw)?
                }
                pending += &decode(&raw, font)?;
                if pending.len() > MAX_TEXT {
                    return Err(BAD);
                }
            }
            continue;
        }
        let start = pos - 1;
        while pos < b.len() && !b[pos].is_ascii_whitespace() && !b"[]()<>/%".contains(&b[pos]) {
            pos += 1
        }
        let tok = std::str::from_utf8(&b[start..pos]).map_err(|_| BAD)?;
        match tok {
            "BT" => in_text = true,
            "ET" | "Td" | "TD" | "T*" | "Tm" => {
                if !text.is_empty() {
                    doc.push("글", std::mem::take(&mut text))?
                }
                if tok == "ET" {
                    in_text = false
                }
            }
            "Tj" | "TJ" | "'" | "\"" if in_text => {
                text += &pending;
                pending.clear();
                if text.len() > MAX_TEXT {
                    return Err(BAD);
                }
            }
            "Tf" => font = fonts.get(&name),
            "BI" => return Err("PDF 인라인 이미지 미지원"),
            _ if tok.starts_with('/') => name = tok[1..].into(),
            _ => (),
        }
    }
    if in_text || !pending.is_empty() {
        return Err(BAD);
    }
    Ok(())
}
fn pages(
    id: usize,
    objects: &Objects<'_>,
    seen: &mut HashSet<usize>,
    list: &mut Vec<usize>,
    depth: u8,
) -> Result<()> {
    if depth > 32 || !seen.insert(id) {
        return Err(BAD);
    }
    let w = words(objects.get(&id).ok_or(BAD)?.dict);
    match after(&w, "Type") {
        Some("Pages") => {
            let mut i = w.iter().position(|&x| x == "Kids").ok_or(BAD)? + 1;
            while w.get(i + 2) == Some(&"R") {
                pages(number(w.get(i))?, objects, seen, list, depth + 1)?;
                i += 3
            }
        }
        Some("Page") => list.push(id),
        _ => return Err(BAD),
    }
    Ok(())
}
pub(super) fn parse(b: &[u8]) -> Result<Document> {
    let objects = objects(b)?;
    let mut budget = 32 << 20;
    let mut doc = Document::default();
    let mut list = vec![];
    let mut catalogs = 0;
    for obj in objects.values() {
        let w = words(obj.dict);
        if after(&w, "Type") == Some("Catalog") {
            catalogs += 1;
            if catalogs > 1 {
                return Err(BAD);
            }
            let id = after(&w, "Pages").ok_or(BAD)?.parse().map_err(|_| BAD)?;
            pages(id, &objects, &mut HashSet::new(), &mut list, 0)?;
        }
    }
    if list.is_empty() || list.len() > 512 {
        return Err(BAD);
    }
    for &id in &list {
        let page = objects.get(&id).ok_or(BAD)?;
        let mut w = words(page.dict);
        for k in ["Resources", "Font"] {
            if let Some(j) = after(&w, k).and_then(|x| x.parse::<usize>().ok()) {
                w.extend(words(objects.get(&j).ok_or(BAD)?.dict));
            }
        }
        let mut fonts = BTreeMap::new();
        for refer in w.windows(4).filter(|t| t[3] == "R") {
            let Ok(n) = refer[1].parse::<usize>() else {
                continue;
            };
            let Some(obj) = objects.get(&n) else { continue };
            let keys = words(obj.dict);
            if after(&keys, "Subtype") == Some("Type0") && !keys.contains(&"ToUnicode") {
                return Err(FONT);
            }
            if let Some(num) = after(&keys, "ToUnicode") {
                let m = objects
                    .get(&num.parse::<usize>().map_err(|_| FONT)?)
                    .ok_or(FONT)?;
                fonts.insert(refer[0].to_owned(), cmap(&stream(m, &mut budget)?)?);
            }
        }
        doc.push("page", String::new())?;
        if let Some(i) = w.iter().position(|&x| x == "Contents") {
            let mut j = i + 1;
            while w.get(j + 2) == Some(&"R") {
                let part = objects.get(&number(w.get(j))?).ok_or(BAD)?;
                content(&stream(part, &mut budget)?, &fonts, &mut doc)?;
                j += 3;
            }
            if j == i + 1 {
                return Err(BAD);
            }
        }
    }
    doc.scope = format!("PDF · {}쪽 · 직접 텍스트만, 그림/양식 미확인", list.len());
    Ok(doc)
}
