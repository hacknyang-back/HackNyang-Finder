//! 찾기용 글자 읽기. 격리한 자식이 읽기 전용 파일 핸들 하나만 받아 필요한 조각만 읽는다.
//! 매크로, 바깥 연결, 그림은 열지 않는다. 결과는 한 줄에 한 문단이며 위치 줄은 \u{2}로 시작한다.
use super::*;
use crate::list::State;
use quick_xml::{Reader, events::Event};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Seek, SeekFrom, Write},
};

pub const PLACE: char = '\u{2}';
/// 한 문서에서 기억하는 글자의 한도. 넘으면 앞부분만 읽었다고 말한다.
const KEEP: usize = 3 << 20;
const PART: u64 = 48 << 20;
const WHOLE: u64 = 64 << 20;
const PLAIN: u64 = 4 << 20;

type Out<T> = std::result::Result<T, State>;

pub fn readable(ext: &str) -> bool {
    matches!(
        ext,
        "docx" | "docm" | "pptx" | "pptm" | "ppsx" | "xlsx" | "xlsm" | "hwpx" | "hwp" | "pdf"
    ) || plain(ext)
}
fn plain(ext: &str) -> bool {
    matches!(
        ext,
        "txt"
            | "md"
            | "csv"
            | "tsv"
            | "log"
            | "srt"
            | "html"
            | "htm"
            | "css"
            | "rs"
            | "py"
            | "c"
            | "cpp"
            | "h"
            | "java"
            | "js"
            | "ts"
            | "go"
            | "sql"
            | "sh"
            | "yml"
            | "yaml"
            | "json"
            | "xml"
            | "ipynb"
            | "tex"
    )
}

#[derive(Default)]
struct Sheet {
    text: String,
    place: String,
    told: bool,
    full: bool,
}
impl Sheet {
    fn at(&mut self, place: String) {
        self.place = place;
        self.told = false;
    }
    fn line(&mut self, s: &str) {
        if self.full {
            return;
        }
        let s = s
            .split(|c: char| c.is_whitespace() || c.is_control())
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if s.is_empty() {
            return;
        }
        if self.text.len() + s.len() + self.place.len() + 3 > KEEP {
            self.full = true;
            return;
        }
        if !self.told && !self.place.is_empty() {
            self.text.push(PLACE);
            self.text += &self.place;
            self.text.push('\n');
            self.told = true;
        }
        self.text += &s;
        self.text.push('\n')
    }
}

struct Part {
    method: u16,
    packed: u64,
    size: u64,
    at: u64,
}
struct Zip<'a> {
    f: &'a mut File,
    parts: BTreeMap<String, Part>,
    budget: u64,
}
fn n16(b: &[u8], n: usize) -> Out<u64> {
    Ok(u16::from_le_bytes(b.get(n..n + 2).ok_or(State::Broken)?.try_into().unwrap()) as u64)
}
fn n32(b: &[u8], n: usize) -> Out<u64> {
    Ok(u32::from_le_bytes(b.get(n..n + 4).ok_or(State::Broken)?.try_into().unwrap()) as u64)
}
impl<'a> Zip<'a> {
    fn open(f: &'a mut File, len: u64) -> Out<Self> {
        let tail = len.min(66_000);
        let end = piece(f, len - tail, tail)?;
        let at = end
            .windows(4)
            .rposition(|w| w == b"PK\x05\x06")
            .ok_or(State::Broken)?;
        let (count, size, start) = (
            n16(&end, at + 10)?,
            n32(&end, at + 12)?,
            n32(&end, at + 16)?,
        );
        if count > 20_000 || size > 8 << 20 || start + size > len {
            return Err(State::Broken);
        }
        let b = piece(f, start, size)?;
        let mut pos = 0;
        let mut parts = BTreeMap::new();
        for _ in 0..count {
            let h = b.get(pos..pos + 46).ok_or(State::Broken)?;
            if !h.starts_with(b"PK\x01\x02") {
                return Err(State::Broken);
            }
            if n16(h, 8)? & 1 != 0 {
                return Err(State::Locked);
            }
            let (a, x, y) = (n16(h, 28)?, n16(h, 30)?, n16(h, 32)?);
            let name = b
                .get(pos + 46..pos + 46 + a as usize)
                .ok_or(State::Broken)?;
            parts.insert(
                String::from_utf8_lossy(name).to_lowercase(),
                Part {
                    method: n16(h, 10)? as u16,
                    packed: n32(h, 20)?,
                    size: n32(h, 24)?,
                    at: n32(h, 42)?,
                },
            );
            pos += 46 + (a + x + y) as usize;
        }
        Ok(Self {
            f,
            parts,
            budget: 160 << 20,
        })
    }
    fn has(&self, name: &str) -> bool {
        self.parts.contains_key(name)
    }
    fn read(&mut self, name: &str) -> Out<String> {
        let p = self.parts.get(name).ok_or(State::Broken)?;
        // 중앙 목록의 크기를 믿지 않는다. 실제로 풀린 양으로 다시 끊는다.
        if p.size > PART || p.packed > PART || p.size > p.packed.saturating_mul(1100) + 4096 {
            return Err(State::Big);
        }
        self.budget = self.budget.checked_sub(p.size).ok_or(State::Big)?;
        let head = piece(self.f, p.at, 30)?;
        if !head.starts_with(b"PK\x03\x04") {
            return Err(State::Broken);
        }
        let skip = 30 + n16(&head, 26)? + n16(&head, 28)?;
        let raw = piece(self.f, p.at + skip, p.packed)?;
        let data = match p.method {
            0 => raw,
            8 => {
                let mut out = Vec::with_capacity(p.size as usize);
                flate2::read::DeflateDecoder::new(&raw[..])
                    .take(p.size + 1)
                    .read_to_end(&mut out)
                    .map_err(|_| State::Broken)?;
                if out.len() as u64 != p.size {
                    return Err(State::Broken);
                }
                out
            }
            _ => return Err(State::Unsupported),
        };
        String::from_utf8(data).map_err(|_| State::Unsupported)
    }
}
fn piece(f: &mut File, at: u64, len: u64) -> Out<Vec<u8>> {
    let mut b = vec![0; len as usize];
    f.seek(SeekFrom::Start(at)).map_err(|_| State::Broken)?;
    f.read_exact(&mut b).map_err(|_| State::Broken)?;
    Ok(b)
}

enum Tag<'a> {
    Open(&'a str, &'a dyn Fn(&str) -> Option<String>),
    Close(&'a str),
    Text(&'a str),
}
/// 여는 표시, 닫는 표시, 글자만 순서대로 넘긴다. 외부 엔티티는 풀지 않는다.
fn walk(xml: &str, mut f: impl FnMut(Tag) -> Out<()>) -> Out<()> {
    let mut r = Reader::from_str(xml.trim_start_matches('\u{feff}'));
    r.config_mut().expand_empty_elements = true;
    let mut depth = 0usize;
    loop {
        match r.read_event().map_err(|_| State::Broken)? {
            Event::Start(s) => {
                depth += 1;
                if depth > 200 {
                    return Err(State::Broken);
                }
                let get = |want: &str| {
                    s.attributes().flatten().find_map(|a| {
                        let k: &str = a.key.as_ref();
                        (k == want).then(|| {
                            a.normalized_value(Default::default())
                                .map(|v| v.into_owned())
                                .ok()
                        })?
                    })
                };
                f(Tag::Open(s.local_name().as_ref(), &get))?
            }
            Event::End(s) => {
                depth = depth.saturating_sub(1);
                f(Tag::Close(s.local_name().as_ref()))?
            }
            Event::Text(s) => f(Tag::Text(&s))?,
            Event::CData(s) => f(Tag::Text(&s))?,
            Event::GeneralRef(s) => {
                if let Ok(t) = quick_xml::escape::unescape(&format!("&{};", &*s)) {
                    f(Tag::Text(&t))?
                }
            }
            Event::DocType(_) => return Err(State::Broken),
            Event::Eof => return Ok(()),
            _ => (),
        }
    }
}

/// 문단 안의 글자만 모은다. 같은 글상자의 옛 방식 사본과 쪽 번호 칸은 건너뛴다.
fn paragraphs(xml: &str, out: &mut Sheet) -> Out<()> {
    let (mut line, mut text, mut skip) = (String::new(), false, 0);
    walk(xml, |t| {
        match t {
            Tag::Open(n, _) => {
                if skip > 0 || matches!(n, "Fallback" | "fld") {
                    skip += 1;
                    return Ok(());
                }
                match n {
                    "t" => text = true,
                    "tab" | "br" | "lineBreak" | "cr" | "nbSpace" | "fwSpace" => line.push(' '),
                    "p" | "tc" => {
                        out.line(&line);
                        line.clear()
                    }
                    _ => (),
                }
            }
            Tag::Close(n) => {
                if skip > 0 {
                    skip -= 1;
                    return Ok(());
                }
                match n {
                    "t" => text = false,
                    "p" | "tc" => {
                        out.line(&line);
                        line.clear()
                    }
                    _ => (),
                }
            }
            Tag::Text(s) if text && skip == 0 => line += s,
            _ => (),
        }
        Ok(())
    })?;
    out.line(&line);
    Ok(())
}

/// 관계 파일에서 내부 파일만 고른다. 바깥 주소는 읽지도 기억하지도 않는다.
fn relations(zip: &mut Zip, part: &str) -> BTreeMap<String, String> {
    let (dir, name) = part.rsplit_once('/').unwrap_or(("", part));
    let mut out = BTreeMap::new();
    let Ok(xml) = zip.read(&format!("{dir}/_rels/{name}.rels")) else {
        return out;
    };
    let _ = walk(&xml, |t| {
        if let Tag::Open("Relationship", get) = t
            && get("TargetMode").is_none_or(|m| m.eq_ignore_ascii_case("internal"))
            && let (Some(id), Some(target)) = (get("Id"), get("Target"))
        {
            let mut path = if target.starts_with('/') {
                vec![]
            } else {
                dir.split('/').collect::<Vec<_>>()
            };
            for s in target.split('/') {
                match s {
                    "" | "." => (),
                    ".." => {
                        path.pop();
                    }
                    _ => path.push(s),
                }
            }
            out.insert(id, path.join("/").to_lowercase());
        }
        Ok(())
    });
    out
}

fn slides(zip: &mut Zip, out: &mut Sheet) -> Out<()> {
    let main = "ppt/presentation.xml";
    let xml = zip.read(main)?;
    let links = relations(zip, main);
    let mut order = vec![];
    walk(&xml, |t| {
        if let Tag::Open("sldId", get) = t
            && let Some(p) = get("r:id").and_then(|id| links.get(&id).cloned())
        {
            order.push(p)
        }
        Ok(())
    })?;
    if order.is_empty() {
        // 관계 이름이 특이한 문서는 파일 번호 순서로 읽는다.
        order = zip
            .parts
            .keys()
            .filter(|k| k.starts_with("ppt/slides/slide") && k.ends_with(".xml"))
            .cloned()
            .collect();
        order.sort_by_key(|k| (k.len(), k.clone()));
    }
    for (i, slide) in order.iter().take(3000).enumerate() {
        if out.full {
            break;
        }
        let Ok(xml) = zip.read(slide) else { continue };
        out.at(format!("슬라이드 {}", i + 1));
        paragraphs(&xml, out)?;
        let notes = relations(zip, slide)
            .into_values()
            .find(|p| p.starts_with("ppt/notesslides/"));
        if let Some(xml) = notes.and_then(|p| zip.read(&p).ok()) {
            out.at(format!("슬라이드 {} 노트", i + 1));
            paragraphs(&xml, out)?;
        }
    }
    Ok(())
}

fn tables(zip: &mut Zip, out: &mut Sheet) -> Out<()> {
    let main = "xl/workbook.xml";
    let xml = zip.read(main)?;
    let links = relations(zip, main);
    let mut sheets = vec![];
    walk(&xml, |t| {
        if let Tag::Open("sheet", get) = t {
            sheets.push((
                get("name").unwrap_or_default(),
                get("r:id").and_then(|id| links.get(&id).cloned()),
            ))
        }
        Ok(())
    })?;
    let mut shared: Vec<String> = vec![];
    if zip.has("xl/sharedstrings.xml") {
        let xml = zip.read("xl/sharedstrings.xml")?;
        let (mut s, mut text, mut skip) = (String::new(), false, false);
        walk(&xml, |t| {
            match t {
                Tag::Open("si", _) => s.clear(),
                Tag::Open("t", _) => text = !skip,
                Tag::Open("rPh", _) => skip = true,
                Tag::Close("rPh") => skip = false,
                Tag::Close("t") => text = false,
                Tag::Close("si") => shared.push(std::mem::take(&mut s)),
                Tag::Text(t) if text => s += t,
                _ => (),
            }
            Ok(())
        })?;
    }
    for (name, path) in sheets.into_iter().take(1000) {
        out.at(format!("시트 {name}"));
        out.line(&name);
        let Some(xml) = path
            .filter(|p| p.starts_with("xl/worksheets/"))
            .and_then(|p| zip.read(&p).ok())
        else {
            continue;
        };
        let (mut kind, mut value, mut on) = (String::new(), String::new(), false);
        walk(&xml, |t| {
            match t {
                Tag::Open("c", get) => {
                    kind = get("t").unwrap_or_default();
                    value.clear()
                }
                Tag::Open("v" | "t", _) => on = true,
                Tag::Close("v" | "t") => on = false,
                Tag::Text(s) if on => value += s,
                // 수식은 계산하지 않는다. 저장된 글자 결과만 읽는다.
                Tag::Close("c") => match kind.as_str() {
                    "s" => {
                        if let Some(s) =
                            value.trim().parse().ok().and_then(|n: usize| shared.get(n))
                        {
                            out.line(s)
                        }
                    }
                    "str" | "inlineStr" => out.line(&value),
                    _ => (),
                },
                _ => (),
            }
            if out.full {
                Err(State::Partial)
            } else {
                Ok(())
            }
        })
        .or_else(|e| if e == State::Partial { Ok(()) } else { Err(e) })?;
    }
    Ok(())
}

fn package(f: &mut File, len: u64, ext: &str, out: &mut Sheet) -> Out<()> {
    let head = piece(f, 0, 8.min(len))?;
    // 암호를 건 오피스 문서는 ZIP이 아니라 복합 파일이다.
    if head.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Err(State::Locked);
    }
    let mut zip = Zip::open(f, len)?;
    match ext {
        "pptx" | "pptm" | "ppsx" => slides(&mut zip, out),
        "xlsx" | "xlsm" => tables(&mut zip, out),
        "hwpx" => {
            if let Ok(x) = zip.read("meta-inf/manifest.xml")
                && x.contains("encryption-data")
            {
                return Err(State::Locked);
            }
            let mut parts = zip
                .parts
                .keys()
                .filter(|k| k.starts_with("contents/section") && k.ends_with(".xml"))
                .cloned()
                .collect::<Vec<_>>();
            parts.sort_by_key(|k| (k.len(), k.clone()));
            if parts.is_empty() {
                return Err(State::Broken);
            }
            for p in parts {
                paragraphs(&zip.read(&p)?, out)?
            }
            Ok(())
        }
        _ => {
            paragraphs(&zip.read("word/document.xml")?, out)?;
            let more = zip
                .parts
                .keys()
                .filter(|k| {
                    ["header", "footer", "footnotes", "endnotes"]
                        .iter()
                        .any(|n| k.starts_with(&format!("word/{n}")))
                        && k.ends_with(".xml")
                })
                .cloned()
                .collect::<Vec<_>>();
            for p in more {
                let _ = paragraphs(&zip.read(&p).unwrap_or_default(), out);
            }
            Ok(())
        }
    }
}

fn old_error(s: &str) -> State {
    if s.contains("보호") || s.contains("암호") {
        State::Locked
    } else if s.contains("초과") {
        State::Big
    } else if s.contains("미지원") || s.contains("지원하지 않") || s.contains("만 지원")
    {
        State::Unsupported
    } else if s.contains("텍스트 없음") {
        State::Image
    } else {
        State::Broken
    }
}

fn read(f: &mut File, ext: &str) -> Out<Sheet> {
    let len = f.metadata().map_err(|_| State::Broken)?.len();
    let mut out = Sheet::default();
    if len == 0 {
        return Err(State::Empty);
    }
    if plain(ext) {
        let mut b = piece(f, 0, len.min(PLAIN))?;
        if len > PLAIN {
            // 글자 중간에서 자르지 않는다.
            let cut = b.iter().rposition(|&c| c == b'\n').ok_or(State::Big)?;
            b.truncate(cut + 1);
            out.full = true;
        }
        let text = crate::query::decode(&b).map_err(|_| State::Broken)?;
        let text = if matches!(ext, "html" | "htm") {
            lesson::static_text(&text).map_err(|_| State::Broken)?
        } else {
            text
        };
        let cut = std::mem::take(&mut out.full);
        text.lines().for_each(|l| out.line(l));
        out.full |= cut;
        return Ok(out);
    }
    if !matches!(ext, "hwp" | "pdf") {
        package(f, len, ext, &mut out)?;
        return Ok(out);
    }
    if len > WHOLE {
        return Err(State::Big);
    }
    let b = piece(f, 0, len)?;
    if ext == "pdf" {
        let sheet = std::cell::RefCell::new(out);
        let cut = paper::read(
            &b,
            &mut |n| sheet.borrow_mut().at(format!("{n}쪽")),
            &mut |s| sheet.borrow_mut().line(s),
            &|| sheet.borrow().full,
        )?;
        let mut out = sheet.into_inner();
        if out.text.is_empty() {
            return Err(State::Image);
        }
        out.full |= cut;
        return Ok(out);
    }
    let doc = legacy::parse(&b).map_err(old_error)?;
    let mut page = 0;
    for (kind, text) in &doc.blocks {
        if kind == "page" {
            page += 1;
            out.at(format!("{page}쪽"))
        }
        out.line(text)
    }
    out.full |= doc.partial;
    Ok(out)
}

pub fn child(ext: &str) {
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    let mut f = std::mem::ManuallyDrop::new(unsafe {
        File::from_raw_handle(std::io::stdin().as_raw_handle())
    });
    let mut w = std::io::stdout().lock();
    let (state, text) = match read(&mut f, ext) {
        Ok(s) if s.text.is_empty() => (State::Empty, String::new()),
        Ok(s) => (if s.full { State::Partial } else { State::Read }, s.text),
        Err(e) => (e, String::new()),
    };
    let _ = w
        .write_all(&[state as u8])
        .and_then(|_| w.write_all(text.as_bytes()));
}

/// 자식의 대답도 믿지 않는다.
pub fn ask(f: File, ext: &str, stop: &dyn Fn() -> bool) -> Option<(State, String)> {
    let data = match worker::ask(f, "--find-text", ext, KEEP + 1, 20, stop) {
        Ok(d) => d,
        Err(worker::Trouble::Stopped) => return None,
        Err(worker::Trouble::Slow) => return Some((State::Big, String::new())),
        Err(worker::Trouble::Died) => return Some((State::Broken, String::new())),
    };
    let Some((state, text)) = data
        .split_first()
        .and_then(|(n, t)| Some((State::from(*n)?, String::from_utf8(t.to_vec()).ok()?)))
    else {
        return Some((State::Broken, String::new()));
    };
    Some((state, if state.read() { text } else { String::new() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut out, mut dir) = (vec![], vec![]);
        for (name, text) in files {
            let mut z = vec![];
            flate2::read::DeflateEncoder::new(text.as_bytes(), flate2::Compression::fast())
                .read_to_end(&mut z)
                .unwrap();
            let at = out.len() as u32;
            let mut head = vec![20, 0, 0, 0, 8, 0, 0, 0, 0, 0];
            head.extend(crc32fast::hash(text.as_bytes()).to_le_bytes());
            head.extend((z.len() as u32).to_le_bytes());
            head.extend((text.len() as u32).to_le_bytes());
            head.extend((name.len() as u16).to_le_bytes());
            head.extend([0, 0]);
            out.extend(b"PK\x03\x04");
            out.extend(&head);
            out.extend(name.as_bytes());
            out.extend(z);
            dir.extend(b"PK\x01\x02\x14\0");
            dir.extend(&head);
            dir.extend([0; 10]);
            dir.extend(at.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&dir);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }
    fn run(ext: &str, data: &[u8]) -> Out<Sheet> {
        let p = crate::check::sandbox().join(format!("문서.{ext}"));
        fs::write(&p, data).unwrap();
        read(&mut File::open(p).unwrap(), ext)
    }
    const RELS: &str = r#"<Relationships xmlns="r">"#;

    #[test]
    fn slides_follow_the_real_order_and_keep_notes() {
        let slide = |s: &str| {
            format!(
                r#"<p:sld xmlns:p="p" xmlns:a="a"><a:p><a:r><a:t>{s}</a:t></a:r><a:r><a:t> 네트워크</a:t></a:r></a:p><a:tbl><a:tr><a:tc><a:p><a:r><a:t>표 안 &amp; 글자</a:t></a:r></a:p></a:tc></a:tr></a:tbl><a:p><a:fld type="slidenum"><a:t>77</a:t></a:fld></a:p></p:sld>"#
            )
        };
        let data = zip(&[
            (
                "ppt/presentation.xml",
                r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="b"/><p:sldId id="257" r:id="a"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                &format!(
                    r#"{RELS}<Relationship Id="a" Target="slides/slide1.xml"/><Relationship Id="b" Target="/ppt/slides/slide2.xml"/></Relationships>"#
                ),
            ),
            ("ppt/slides/slide1.xml", &slide("첫 파일")),
            ("ppt/slides/slide2.xml", &slide("도커")),
            (
                "ppt/slides/_rels/slide2.xml.rels",
                &format!(
                    r#"{RELS}<Relationship Id="x" Target="https://example.com/" TargetMode="External"/><Relationship Id="n" Target="../notesSlides/notesSlide1.xml"/></Relationships>"#
                ),
            ),
            (
                "ppt/notesSlides/notesSlide1.xml",
                r#"<n xmlns:a="a"><a:p><a:r><a:t>발표자만 보는 말</a:t></a:r></a:p></n>"#,
            ),
            ("ppt/vbaProject.bin", "macro"),
        ]);
        let s = run("pptx", &data).unwrap();
        assert_eq!(
            s.text,
            "\u{2}슬라이드 1\n도커 네트워크\n표 안 & 글자\n\u{2}슬라이드 1 노트\n발표자만 보는 말\n\u{2}슬라이드 2\n첫 파일 네트워크\n표 안 & 글자\n"
        );
    }
    #[test]
    fn sheets_read_words_and_saved_results() {
        let data = zip(&[
            (
                "xl/workbook.xml",
                r#"<workbook xmlns:r="r"><sheets><sheet name="1반 성적" r:id="q"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                &format!(
                    r#"{RELS}<Relationship Id="q" Target="worksheets/sheet1.xml"/></Relationships>"#
                ),
            ),
            (
                "xl/sharedStrings.xml",
                r#"<sst><si><t>도커</t></si><si><r><t>쿠버</t></r><r><t>네티스</t></r><rPh><t>읽는 법</t></rPh></si></sst>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet><c r="A1" t="s"><v>1</v></c><c r="A2"><v>95</v></c><c r="A3" t="str"><f>A1&amp;"!"</f><v>합격</v></c><c r="A4" t="inlineStr"><is><t>직접 쓴 글</t></is></c><c t="s"><v>99</v></c></worksheet>"#,
            ),
        ]);
        assert_eq!(
            run("xlsx", &data).unwrap().text,
            "\u{2}시트 1반 성적\n1반 성적\n쿠버네티스\n합격\n직접 쓴 글\n"
        );
    }
    #[test]
    fn documents_with_links_are_still_searchable() {
        let data = zip(&[
            (
                "word/document.xml",
                r#"<w:document xmlns:w="w" xmlns:mc="m"><w:p><w:r><w:t>도커를 </w:t></w:r><w:hyperlink r:id="x" xmlns:r="r"><w:r><w:t>배운다</w:t></w:r></w:hyperlink></w:p><mc:AlternateContent><mc:Choice><w:p><w:t>상자</w:t></w:p></mc:Choice><mc:Fallback><w:p><w:t>상자</w:t></w:p></mc:Fallback></mc:AlternateContent></w:document>"#,
            ),
            (
                "word/footnotes.xml",
                r#"<w:f xmlns:w="w"><w:p><w:t>각주</w:t></w:p></w:f>"#,
            ),
        ]);
        assert_eq!(
            run("docx", &data).unwrap().text,
            "도커를 배운다\n상자\n각주\n"
        );
    }
    #[test]
    fn hostile_documents_give_a_reason() {
        let why = |ext: &str, b: &[u8]| run(ext, b).err();
        assert_eq!(
            why("docx", &[0xd0, 0xcf, 0x11, 0xe0, 1, 2, 3, 4, 5]),
            Some(State::Locked)
        );
        assert_eq!(why("pptx", b"PK not really"), Some(State::Broken));
        assert_eq!(why("txt", b""), Some(State::Empty));
        // 아주 잘 눌리는 내용과 속인 크기.
        let bomb = zip(&[("word/document.xml", &"a".repeat(60 << 20))]);
        assert_eq!(why("docx", &bomb), Some(State::Big));
        let mut lied = zip(&[("word/document.xml", &"<p>a</p>".repeat(2000))]);
        let at = lied.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        lied[at + 24..at + 28].copy_from_slice(&9u32.to_le_bytes());
        assert_eq!(why("docx", &lied), Some(State::Broken));
        let deep = zip(&[("word/document.xml", &"<a>".repeat(5000))]);
        assert_eq!(why("docx", &deep), Some(State::Broken));
        let dtd = zip(&[("word/document.xml", r#"<!DOCTYPE x [<!ENTITY a "b">]><p/>"#)]);
        assert_eq!(why("docx", &dtd), Some(State::Broken));
        let good = zip(&[("word/document.xml", "<d><p><t>끝</t></p></d>")]);
        for n in 0..good.len() - 2 {
            let _ = run("docx", &good[..n]).err().unwrap();
        }
    }
    #[test]
    fn long_plain_text_says_it_was_cut() {
        let s = run("txt", "도커 수업 기록\n".repeat(300_000).as_bytes()).unwrap();
        assert!(s.full && s.text.ends_with("기록\n") && s.text.len() <= KEEP);
    }
}
