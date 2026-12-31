//! ZIP 내용은 메모리에서만 읽는다. 중앙 디렉터리와 로컬 헤더를 교차 확인한다.
use super::*;
use quick_xml::{NsReader, events::Event, name::ResolveResult};
use std::collections::{BTreeMap, HashSet};

const DAMAGED: &str = "ZIP 구조 손상 또는 미지원";
const PATH: &str = "안전하지 않은 내부 경로";
const XML: &str = "XML 구조 손상";
const LINK: &str = "외부 참조 또는 실행 요소";
const LIMIT: &str = "해제 크기·비율 또는 항목 제한 초과";

fn u16at(b: &[u8], n: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(b.get(n..n + 2).ok_or(DAMAGED)?.try_into().unwrap()) as usize)
}
fn u32at(b: &[u8], n: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(b.get(n..n + 4).ok_or(DAMAGED)?.try_into().unwrap()) as usize)
}
fn safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 512
        && !name.contains(['\\', ':', '%', '\0'])
        && name.split('/').count() <= 20
        && name
            .trim_end_matches('/')
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != "..")
}
type Parts = BTreeMap<String, Vec<u8>>;

fn unpack(b: &[u8]) -> Result<Parts> {
    let mut files = Parts::new();
    let end = b.len().checked_sub(22).ok_or(DAMAGED)?;
    if b.get(end..end + 4) != Some(b"PK\x05\x06")
        || u32at(b, end + 4)? != 0
        || u16at(b, end + 20)? != 0
    {
        return Err(DAMAGED);
    }
    let count = u16at(b, end + 10)?;
    if count > 1024 || count != u16at(b, end + 8)? {
        return Err(LIMIT);
    }
    let central = u32at(b, end + 16)?;
    if central + u32at(b, end + 12)? != end {
        return Err(DAMAGED);
    }
    let mut pos = central;
    let mut names = HashSet::new();
    let mut total = 0;
    let mut ranges = vec![];
    for _ in 0..count {
        let header = b.get(pos..pos + 46).ok_or(DAMAGED)?;
        if !header.starts_with(b"PK\x01\x02") {
            return Err(DAMAGED);
        }
        let flags = u16at(header, 8)?;
        let method = u16at(header, 10)?;
        if flags & !0x80e != 0 || !matches!(method, 0 | 8) {
            return Err("암호화 또는 미지원 ZIP 방식");
        }
        let compressed = u32at(header, 20)?;
        let size = u32at(header, 24)?;
        total += size;
        if total > 32 << 20 || size > 12 << 20 || size > compressed * 150 + 4096 {
            return Err(LIMIT);
        }
        let len = u16at(header, 28)?;
        let name = std::str::from_utf8(b.get(pos + 46..pos + 46 + len).ok_or(DAMAGED)?)
            .map_err(|_| PATH)?;
        if !safe(name) || !names.insert(name.to_lowercase()) || u32at(header, 38)? >> 28 == 10 {
            return Err(PATH);
        }
        let local = u32at(header, 42)?;
        if b.get(local..local + 4) != Some(b"PK\x03\x04")
            || flags != u16at(b, local + 6)?
            || method != u16at(b, local + 8)?
            || len != u16at(b, local + 26)?
            || b.get(local + 30..local + 30 + len) != Some(name.as_bytes())
        {
            return Err(DAMAGED);
        }
        if flags & 8 == 0
            && (u32at(b, local + 14)? != u32at(header, 16)?
                || u32at(b, local + 18)? != compressed
                || u32at(b, local + 22)? != size)
        {
            return Err(DAMAGED);
        }
        let off = local + 30 + len + u16at(b, local + 28)?;
        if off + compressed > central {
            return Err(DAMAGED);
        }
        ranges.push((local, off + compressed));
        let raw = &b[off..off + compressed];
        let data = if method == 8 {
            inflate(raw, size, false)?
        } else {
            raw.to_vec()
        };
        if data.len() != size || crc32fast::hash(&data) as usize != u32at(header, 16)? {
            return Err("ZIP 검사값 오류");
        }
        if !name.ends_with('/') {
            files.insert(name.into(), data);
        }
        pos += 46 + len + u16at(header, 30)? + u16at(header, 32)?;
    }
    ranges.sort_unstable();
    if pos != end || ranges.windows(2).any(|w| w[0].1 > w[1].0) {
        return Err(DAMAGED);
    }
    Ok(files)
}

type Attrs = BTreeMap<String, String>;
fn tag(name: &str) -> Result<String> {
    Ok(name.rsplit(':').next().ok_or(XML)?.to_ascii_lowercase())
}
fn check_link(key: &str, value: &str) -> Result<()> {
    let t = value.trim().to_ascii_lowercase();
    if (key == "targetmode" && t != "internal")
        || (matches!(
            key,
            "href"
                | "src"
                | "target"
                | "url"
                | "base"
                | "filepath"
                | "location"
                | "schemalocation"
                | "command"
        ) && (t.contains(':')
            || (t.starts_with('/') && !(key == "target" && t.starts_with("/word/")))
            || t.contains('\\')
            || t.contains('%')
            || t.split('/').any(|s| s == "..")))
    {
        return Err(LINK);
    }
    Ok(())
}
fn xml(
    bytes: &[u8],
    header: bool,
    mut emit: impl FnMut(&str, &str, &Attrs) -> Result<()>,
) -> Result<()> {
    let text = std::str::from_utf8(bytes).map_err(|_| "XML 문자 인코딩 미지원")?;
    if text.contains('\0') {
        return Err(XML);
    }
    let mut path = Vec::new();
    let mut must_end = false;
    let mut reader = NsReader::from_str(text.trim_start_matches('\u{feff}'));
    reader.config_mut().expand_empty_elements = true;
    let mut depth = 0;
    let mut roots = 0;
    let mut count = 0;
    let empty = Attrs::new();
    loop {
        count += 1;
        if count > 300000 {
            return Err(LIMIT);
        }
        let (ns, event) = reader.read_resolved_event().map_err(|_| XML)?;
        if must_end && !matches!(event, Event::End(_)) {
            return Err(LINK);
        }
        must_end = false;
        match event {
            Event::Start(s) => {
                if depth == 0 {
                    roots += 1
                }
                depth += 1;
                if depth > 96 || roots > 1 {
                    return Err(XML);
                }
                let name = tag(s.name().as_ref())?;
                // 한글 머리말의 배치 호환 설정만 예외로 둔다. 내용·속성·다른 이름공간은 허용하지 않는다.
                let chain = [
                    "head",
                    "compatibleDocument",
                    "layoutCompatibility",
                    "object",
                ];
                let here = header
                    && matches!(ns,ResolveResult::Bound(uri) if uri.as_ref()=="http://www.hancom.co.kr/hwpml/2011/head")
                    && chain
                        .get(path.len())
                        .is_some_and(|want| s.local_name().as_ref() == *want)
                    && path.last().copied().unwrap_or(true);
                path.push(here);
                if name == "object" {
                    if !here || path.len() != 4 || s.attributes().next().is_some() {
                        return Err(LINK);
                    }
                    must_end = true;
                }
                if matches!(
                    name.as_str(),
                    "script"
                        | "oleobject"
                        | "altchunk"
                        | "include"
                        | "encrypteddata"
                        | "externallink"
                        | "dde"
                        | "instrtext"
                ) {
                    return Err(LINK);
                }
                let mut attrs = Attrs::new();
                for (i, a) in s.attributes().enumerate() {
                    if i >= 128 {
                        return Err(LIMIT);
                    }
                    let a = a.map_err(|_| XML)?;
                    let k = tag(a.key.as_ref())?;
                    if a.key.as_ref().starts_with("xmlns") {
                        continue;
                    }
                    let v = a
                        .normalized_value(Default::default())
                        .map_err(|_| XML)?
                        .into_owned();
                    check_link(&k, &v)?;
                    if attrs.insert(k, v).is_some() {
                        return Err(XML);
                    }
                }
                emit("+", &name, &attrs)?;
            }
            Event::End(s) => {
                if depth == 0 {
                    return Err(XML);
                }
                emit("-", &tag(s.name().as_ref())?, &empty)?;
                path.pop();
                depth -= 1;
            }
            Event::Text(s) => {
                let t = &*s;
                if depth == 0 && !t.trim().is_empty() {
                    return Err(XML);
                }
                emit("=", t, &empty)?;
            }
            Event::CData(s) if depth > 0 => emit("=", &s, &empty)?,
            Event::GeneralRef(s) if depth > 0 => {
                let literal = format!("&{};", &*s);
                let t = quick_xml::escape::unescape(&literal).map_err(|_| XML)?;
                if t.contains('\0') {
                    return Err(XML);
                }
                emit("=", &t, &empty)?;
            }
            Event::Comment(_) => (),
            Event::Decl(_) if roots == 0 => (),
            Event::Eof if roots == 1 && depth == 0 => return Ok(()),
            Event::DocType(_) | Event::PI(_) => return Err("DTD·외부 엔티티 금지"),
            _ => return Err(XML),
        }
    }
}

fn body(data: &[u8], doc: &mut Document, hwpx: bool) -> Result<()> {
    let mut stack = vec![];
    let mut current = String::new();
    let mut text = false;
    let mut first = true;
    let mut paragraphs = 0;
    xml(data, false, |op, name, _| {
        if op == "=" {
            if text {
                current.push_str(name)
            }
            return Ok(());
        }
        if first {
            first = false;
            if name != if hwpx { "sec" } else { "document" } {
                return Err("본문 루트 형식 오류");
            }
        }
        let begin = op == "+";
        match name {
            "t" => text = begin,
            "tab" if begin => current.push('\t'),
            "br" | "linebreak" if begin => current.push('\n'),
            "tbl" | "tr" | "tc" | "p" => {
                if !current.is_empty() {
                    doc.push("글", std::mem::take(&mut current))?
                }
                if begin {
                    if name == "p" {
                        paragraphs += 1
                    }
                    stack.push(name.to_owned());
                    doc.push(name, String::new())?;
                } else {
                    if stack.pop().as_deref() != Some(name) {
                        return Err(XML);
                    }
                    doc.push(&format!("/{name}"), String::new())?;
                }
            }
            _ => (),
        }
        Ok(())
    })?;
    if paragraphs == 0 || !stack.is_empty() || !current.is_empty() {
        return Err("본문 문단 없음");
    }
    Ok(())
}

pub(super) fn parse(data: &[u8], hwpx: bool) -> Result<Document> {
    let parts = unpack(data)?;
    let mut doc = Document::default();
    let mut ids = BTreeMap::new();
    let mut refs = HashSet::new();
    let mut order = vec![];
    for (key, part) in &parts {
        let k = key.to_ascii_lowercase();
        if k.ends_with(".bin") || k.contains("vbaproject") {
            return Err(LINK);
        }
        if k.starts_with("scripts/") {
            continue;
        } // 기본 스크립트 저장소도 실행·추출하지 않는다.
        if k.ends_with(".xml") || k.ends_with(".rels") || k.ends_with(".hpf") || k.ends_with(".rdf")
        {
            let mut spine = false;
            xml(part, hwpx && key == "Contents/header.xml", |op, name, a| {
                if op == "+"
                    && hwpx
                    && let Some(id) = a.get("binaryitemidref")
                {
                    refs.insert(id.clone());
                }
                if hwpx && key == "Contents/content.hpf" {
                    if name == "spine" {
                        spine = op == "+"
                    }
                    if op == "+" && name == "item" {
                        let id = a.get("id").ok_or(XML)?;
                        let href = a.get("href").ok_or(XML)?;
                        if !safe(href) || ids.insert(id.clone(), href.clone()).is_some() {
                            return Err(XML);
                        }
                    }
                    if spine && op == "+" && name == "itemref" {
                        order.push(a.get("idref").ok_or(XML)?.clone());
                    }
                }
                Ok(())
            })?
        }
        if k.starts_with("bindata/")
            || k.starts_with("word/media/")
            || k.starts_with("word/embeddings/")
        {
            doc.asset(part)?;
        }
    }
    if hwpx {
        if parts.get("mimetype").map(Vec::as_slice) != Some(b"application/hwp+zip") {
            return Err("HWPX 형식 정보 오류");
        }
        for id in refs {
            let href = ids.get(&id).ok_or("그림 참조 누락")?;
            if !parts.contains_key(href) && !parts.contains_key(&format!("Contents/{href}")) {
                return Err("그림 파일 누락");
            }
        }
        let mut seen = HashSet::new();
        for id in order {
            let path = ids.get(&id).ok_or("본문 순서 참조 누락")?;
            let path = if path.starts_with("Contents/") {
                path.clone()
            } else {
                format!("Contents/{path}")
            };
            if path == "Contents/header.xml" {
                continue;
            }
            if !path.ends_with(".xml") || !seen.insert(path.clone()) {
                return Err("본문 순서 오류");
            }
            doc.push("section", String::new())?;
            body(parts.get(&path).ok_or("본문 구역 누락")?, &mut doc, true)?;
        }
        if seen.is_empty() {
            return Err("본문 순서 없음");
        }
        if parts
            .keys()
            .any(|k| k.starts_with("Contents/section") && k.ends_with(".xml") && !seen.contains(k))
        {
            return Err("본문 구역 순서 누락");
        }
        doc.scope = format!(
            "HWPX · 구역 {} · 표 셀 {} · 그림/첨부 {}개 지문",
            seen.len(),
            doc.cells(),
            doc.assets.len()
        );
    } else {
        if !parts.contains_key("_rels/.rels") || !parts.contains_key("[Content_Types].xml") {
            return Err("DOCX 형식 정보 누락");
        }
        body(
            parts.get("word/document.xml").ok_or("DOCX 본문 없음")?,
            &mut doc,
            false,
        )?;
        doc.scope = format!(
            "DOCX · 표 셀 {} · 그림/첨부 {}개 지문",
            doc.cells(),
            doc.assets.len()
        );
    }
    Ok(doc)
}
