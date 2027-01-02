//! 찾기용 PDF 글자 읽기. 비교에 쓰는 `pdf.rs`와 달리 깨진 목차나 낯선 구조도 읽을 수 있는 만큼 읽는다.
//! 링크, 스크립트, 첨부, 그림은 해석하지 않는다. 격리된 자식 안에서만 돈다.
use crate::list::State;
use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
    rc::Rc,
};

const DEEP: usize = 24;
const BUDGET: usize = 160 << 20;
const PAGES: usize = 3000;

#[derive(Clone, Debug, PartialEq)]
enum Obj {
    Null,
    Num(f64),
    Name(Vec<u8>),
    Str(Vec<u8>),
    List(Rc<Vec<Obj>>),
    Dict(Rc<Dict>),
    Ref(u32),
    Word(Vec<u8>),
}
type Dict = HashMap<Vec<u8>, Obj>;
impl Obj {
    fn num(&self) -> Option<f64> {
        if let Self::Num(n) = self {
            Some(*n)
        } else {
            None
        }
    }
    fn name(&self) -> Option<&[u8]> {
        if let Self::Name(n) = self {
            Some(n)
        } else {
            None
        }
    }
}

fn blank(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
fn mark(c: u8) -> bool {
    b"()<>[]{}/%".contains(&c)
}
struct Lex<'a> {
    b: &'a [u8],
    p: usize,
}
impl Lex<'_> {
    fn skip(&mut self) {
        while let Some(&c) = self.b.get(self.p) {
            if blank(c) {
                self.p += 1
            } else if c == b'%' {
                while self.b.get(self.p).is_some_and(|c| !matches!(c, 10 | 13)) {
                    self.p += 1
                }
            } else {
                break;
            }
        }
    }
    fn run(&mut self) -> &[u8] {
        let s = self.p;
        while self.b.get(self.p).is_some_and(|&c| !blank(c) && !mark(c)) {
            self.p += 1
        }
        &self.b[s..self.p]
    }
    /// 닫는 표시와 모르는 말은 `Word`로 돌려준다.
    fn next(&mut self, depth: usize) -> Option<Obj> {
        self.skip();
        let c = *self.b.get(self.p)?;
        if depth > DEEP {
            return None;
        }
        match c {
            b'/' => {
                self.p += 1;
                let raw = self.run();
                let mut out = Vec::with_capacity(raw.len());
                let mut i = 0;
                while i < raw.len() {
                    if raw[i] == b'#'
                        && let Some(n) = raw.get(i + 1..i + 3).and_then(hex2)
                    {
                        out.push(n);
                        i += 3
                    } else {
                        out.push(raw[i]);
                        i += 1
                    }
                }
                Some(Obj::Name(out))
            }
            b'(' => Some(Obj::Str(self.text()?)),
            b'<' if self.b.get(self.p + 1) == Some(&b'<') => {
                self.p += 2;
                let mut d = Dict::new();
                loop {
                    match self.next(depth + 1)? {
                        Obj::Name(k) => {
                            let v = self.value(depth + 1)?;
                            if v == Obj::Word(b">>".to_vec()) {
                                break;
                            }
                            d.insert(k, v);
                        }
                        Obj::Word(w) if w == b">>" => break,
                        Obj::Word(w) if w == b"endobj" || w == b"stream" => return None,
                        _ => (),
                    }
                }
                Some(Obj::Dict(Rc::new(d)))
            }
            b'<' => {
                self.p += 1;
                let (mut out, mut high) = (vec![], None);
                while let Some(&c) = self.b.get(self.p) {
                    self.p += 1;
                    if c == b'>' {
                        break;
                    }
                    if let Some(n) = (c as char).to_digit(16) {
                        match high.take() {
                            Some(h) => out.push(h << 4 | n as u8),
                            None => high = Some(n as u8),
                        }
                    }
                }
                out.extend(high.map(|h| h << 4));
                Some(Obj::Str(out))
            }
            b'[' => {
                self.p += 1;
                let mut v = vec![];
                loop {
                    match self.value(depth + 1)? {
                        Obj::Word(w) if w == b"]" => break,
                        Obj::Word(w) if w == b"endobj" => return None,
                        x => v.push(x),
                    }
                    if v.len() > 400_000 {
                        return None;
                    }
                }
                Some(Obj::List(Rc::new(v)))
            }
            b'>' if self.b.get(self.p + 1) == Some(&b'>') => {
                self.p += 2;
                Some(Obj::Word(b">>".to_vec()))
            }
            b']' | b'>' | b'{' | b'}' | b')' => {
                self.p += 1;
                Some(Obj::Word(vec![c]))
            }
            _ => {
                let w = self.run();
                if matches!(w[0], b'0'..=b'9' | b'+' | b'-' | b'.') {
                    let n = std::str::from_utf8(w).ok().and_then(|s| s.parse().ok());
                    return Some(Obj::Num(n.filter(|n: &f64| n.is_finite()).unwrap_or(0.)));
                }
                Some(if w == b"null" {
                    Obj::Null
                } else {
                    Obj::Word(w.to_vec())
                })
            }
        }
    }
    /// 객체 안의 값. `3 0 R`을 한 덩어리로 읽는다.
    fn value(&mut self, depth: usize) -> Option<Obj> {
        let v = self.next(depth)?;
        if let Obj::Num(n) = v
            && n >= 0.
            && n.fract() == 0.
        {
            let back = self.p;
            if let Some(Obj::Num(_)) = self.next(depth) {
                self.skip();
                if self.b.get(self.p) == Some(&b'R')
                    && self.b.get(self.p + 1).is_none_or(|&c| blank(c) || mark(c))
                {
                    self.p += 1;
                    return Some(Obj::Ref(n as u32));
                }
            }
            self.p = back
        }
        Some(v)
    }
    fn text(&mut self) -> Option<Vec<u8>> {
        self.p += 1;
        let (mut out, mut depth) = (vec![], 1);
        loop {
            let c = *self.b.get(self.p)?;
            self.p += 1;
            match c {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(out);
                    }
                }
                b'\\' => {
                    let e = *self.b.get(self.p)?;
                    self.p += 1;
                    out.push(match e {
                        b'n' => 10,
                        b'r' => 13,
                        b't' => 9,
                        b'b' => 8,
                        b'f' => 12,
                        b'0'..=b'7' => {
                            let mut n = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.b.get(self.p) {
                                    Some(&d @ b'0'..=b'7') => {
                                        n = n * 8 + (d - b'0') as u32;
                                        self.p += 1
                                    }
                                    _ => break,
                                }
                            }
                            n as u8
                        }
                        b'\r' => {
                            if self.b.get(self.p) == Some(&b'\n') {
                                self.p += 1
                            }
                            continue;
                        }
                        b'\n' => continue,
                        _ => e,
                    });
                    continue;
                }
                _ => (),
            }
            out.push(c)
        }
    }
}
fn hex2(s: &[u8]) -> Option<u8> {
    u8::from_str_radix(std::str::from_utf8(s).ok()?, 16).ok()
}
fn find(b: &[u8], key: &[u8], from: usize) -> Option<usize> {
    let first = key[0];
    let mut p = from;
    while let Some(n) = b.get(p..)?.iter().position(|&c| c == first) {
        p += n;
        if b[p..].starts_with(key) {
            return Some(p);
        }
        p += 1
    }
    None
}

#[derive(Clone)]
struct Item {
    v: Obj,
    stream: Option<(usize, usize)>,
}
struct Paper<'a> {
    b: &'a [u8],
    all: HashMap<u32, Item>,
    left: usize,
    lost: bool,
}
impl<'a> Paper<'a> {
    /// 목차를 믿지 않고 파일을 처음부터 훑어 객체를 모은다. 나중 것이 이긴다.
    fn open(b: &'a [u8]) -> Result<Self, State> {
        let mut s = Self {
            b,
            all: HashMap::new(),
            left: BUDGET,
            lost: false,
        };
        let mut p = 0;
        let mut packs = vec![];
        while let Some(at) = find(b, b"obj", p) {
            p = at + 3;
            // `12 0 obj`를 뒤에서부터 읽는다.
            let mut i = at;
            let back = |i: &mut usize, f: fn(u8) -> bool| {
                let e = *i;
                while *i > 0 && f(b[*i - 1]) {
                    *i -= 1
                }
                e - *i
            };
            let digit = |c: u8| c.is_ascii_digit();
            back(&mut i, blank);
            if back(&mut i, digit) == 0 || back(&mut i, blank) == 0 {
                continue;
            }
            let e = i;
            if back(&mut i, digit) == 0 {
                continue;
            }
            let Some(id) = std::str::from_utf8(&b[i..e])
                .ok()
                .and_then(|s| s.parse().ok())
            else {
                continue;
            };
            let mut l = Lex { b, p };
            let Some(v) = l.value(0) else { continue };
            l.skip();
            p = l.p;
            let mut stream = None;
            if let Obj::Dict(d) = &v
                && b[p..].starts_with(b"stream")
            {
                let mut from = p + 6;
                if b.get(from) == Some(&b'\r') {
                    from += 1
                }
                if b.get(from) == Some(&b'\n') {
                    from += 1
                }
                let said = d
                    .get(&b"Length"[..])
                    .and_then(Obj::num)
                    .map(|n| from.saturating_add(n as usize))
                    .filter(|&e| {
                        b.get(e..).is_some_and(|t| {
                            let n = t.iter().take(4).take_while(|&&c| blank(c)).count();
                            t[n..].starts_with(b"endstream")
                        })
                    });
                let Some(end) = said.or_else(|| find(b, b"endstream", from)) else {
                    continue;
                };
                stream = Some((from, end));
                p = end;
                match d.get(&b"Type"[..]).and_then(Obj::name) {
                    Some(b"ObjStm") => packs.push(id),
                    Some(b"XRef") if d.contains_key(&b"Encrypt"[..]) => return Err(State::Locked),
                    _ => (),
                }
            }
            s.all.insert(id, Item { v, stream });
            if s.all.len() > 1_000_000 {
                return Err(State::Big);
            }
        }
        let mut t = 0;
        while let Some(at) = find(b, b"trailer", t) {
            t = at + 7;
            if let Some(Obj::Dict(d)) = (Lex { b, p: t }).value(0)
                && d.contains_key(&b"Encrypt"[..])
            {
                return Err(State::Locked);
            }
        }
        for id in packs {
            let Some(data) = s.data(id) else { continue };
            let Some(Obj::Dict(d)) = s.all.get(&id).map(|i| i.v.clone()) else {
                continue;
            };
            let n = s.get(&d, b"N").num().unwrap_or(0.) as usize;
            let first = s.get(&d, b"First").num().unwrap_or(0.) as usize;
            let mut l = Lex { b: &data, p: 0 };
            let mut heads = vec![];
            for _ in 0..n.min(100_000) {
                let (Some(Obj::Num(a)), Some(Obj::Num(o))) = (l.next(0), l.next(0)) else {
                    break;
                };
                heads.push((a as u32, first.saturating_add(o as usize)))
            }
            for (k, o) in heads {
                if let Some(v) = (Lex { b: &data, p: o }).value(0) {
                    s.all.entry(k).or_insert(Item { v, stream: None });
                }
            }
        }
        Ok(s)
    }
    fn open_ref(&self, o: &Obj) -> Obj {
        let mut o = o.clone();
        for _ in 0..8 {
            match o {
                Obj::Ref(n) => o = self.all.get(&n).map_or(Obj::Null, |i| i.v.clone()),
                _ => return o,
            }
        }
        Obj::Null
    }
    fn get(&self, d: &Dict, k: &[u8]) -> Obj {
        d.get(k).map_or(Obj::Null, |v| self.open_ref(v))
    }
    fn dict(&self, d: &Dict, k: &[u8]) -> Option<Rc<Dict>> {
        match self.get(d, k) {
            Obj::Dict(d) => Some(d),
            _ => None,
        }
    }
    fn data(&mut self, id: u32) -> Option<Vec<u8>> {
        let Item {
            v: Obj::Dict(d),
            stream: Some((from, to)),
        } = self.all.get(&id)?.clone()
        else {
            return None;
        };
        let mut b = self.b[from..to].to_vec();
        let list = |o: Obj| match o {
            Obj::List(v) => v.iter().map(|x| self.open_ref(x)).collect(),
            Obj::Null => vec![],
            x => vec![x],
        };
        let (filters, parms) = (
            list(self.get(&d, b"Filter")),
            list(self.get(&d, b"DecodeParms")),
        );
        let mut left = self.left;
        for (i, f) in filters.iter().enumerate() {
            b = match f.name()? {
                b"FlateDecode" | b"Fl" => {
                    let mut out = vec![];
                    // 끝이 잘린 압축도 풀린 데까지는 쓴다.
                    let _ = flate2::read::ZlibDecoder::new(&b[..])
                        .take(left as u64)
                        .read_to_end(&mut out);
                    if let Some(Obj::Dict(p)) = parms.get(i) {
                        let n = |k: &[u8], or| {
                            self.get(p, k)
                                .num()
                                .map_or(or, |n| n.clamp(0., 65536.) as usize)
                        };
                        if n(b"Predictor", 1) >= 10 {
                            out = unfilter(
                                &out,
                                n(b"Columns", 1),
                                (n(b"Colors", 1) * n(b"BitsPerComponent", 8)).div_ceil(8),
                            )
                        }
                    }
                    out
                }
                b"ASCIIHexDecode" | b"AHx" => {
                    let mut s = b"<".to_vec();
                    s.extend(b);
                    match (Lex { b: &s, p: 0 }).next(0)? {
                        Obj::Str(s) => s,
                        _ => return None,
                    }
                }
                b"ASCII85Decode" | b"A85" => ascii85(&b),
                _ => return None,
            };
            left = left.checked_sub(b.len())?;
        }
        self.left = left;
        Some(b)
    }
}
fn unfilter(b: &[u8], columns: usize, unit: usize) -> Vec<u8> {
    let (w, unit) = (columns * unit.max(1), unit.max(1));
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut up = vec![0u8; w];
    for row in b.chunks(w + 1) {
        let mut now = row[1..].to_vec();
        now.resize(w, 0);
        for i in 0..w {
            let a = if i >= unit { now[i - unit] } else { 0 } as i32;
            let (u, c) = (
                up[i] as i32,
                if i >= unit { up[i - unit] } else { 0 } as i32,
            );
            let add = match row[0] {
                1 => a,
                2 => u,
                3 => (a + u) / 2,
                4 => {
                    let p = a + u - c;
                    let (x, y, z) = ((p - a).abs(), (p - u).abs(), (p - c).abs());
                    if x <= y && x <= z {
                        a
                    } else if y <= z {
                        u
                    } else {
                        c
                    }
                }
                _ => 0,
            };
            now[i] = now[i].wrapping_add(add as u8)
        }
        out.extend(&now);
        up = now
    }
    out
}
fn ascii85(b: &[u8]) -> Vec<u8> {
    let (mut out, mut n, mut k) = (vec![], 0u32, 0);
    for &c in b {
        match c {
            b'z' if k == 0 => out.extend([0; 4]),
            b'!'..=b'u' => {
                n = n.wrapping_mul(85).wrapping_add((c - b'!') as u32);
                k += 1;
                if k == 5 {
                    out.extend(n.to_be_bytes());
                    (n, k) = (0, 0)
                }
            }
            b'~' => break,
            _ => (),
        }
    }
    if k > 1 {
        for _ in k..5 {
            n = n.wrapping_mul(85).wrapping_add(84)
        }
        out.extend(&n.to_be_bytes()[..k - 1])
    }
    out
}

/// 글꼴의 글자 번호를 유니코드로 바꾸는 방법.
#[derive(Default)]
struct Font {
    /// 번호의 바이트 수. 0이면 `cp949`처럼 섞여 있다.
    width: usize,
    map: HashMap<u32, String>,
    ranges: Vec<(u32, u32, u32)>,
    way: Way,
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Way {
    #[default]
    Unknown,
    Latin,
    Utf16,
    Korean,
}
fn utf16(b: &[u8]) -> String {
    String::from_utf16_lossy(
        &b.as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect::<Vec<_>>(),
    )
}
fn code(b: &[u8]) -> u32 {
    b.iter().take(4).fold(0, |n, &c| n << 8 | c as u32)
}
fn latin(c: u8) -> char {
    const HIGH: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";
    match c {
        0x80..=0x9f => HIGH.chars().nth(c as usize - 0x80).unwrap(),
        _ => c as char,
    }
}
impl Font {
    fn cmap(&mut self, b: &[u8]) {
        let mut l = Lex { b, p: 0 };
        let mut stack: Vec<Obj> = vec![];
        let mut steps = 0;
        while let Some(o) = l.next(0) {
            steps += 1;
            if steps > 600_000 {
                break;
            }
            let Obj::Word(w) = &o else {
                stack.push(o);
                continue;
            };
            let s = |o: &Obj| match o {
                Obj::Str(s) => s.clone(),
                _ => vec![],
            };
            match &w[..] {
                b"endcodespacerange" => {
                    if let Some(Obj::Str(a)) = stack.last() {
                        self.width = a.len().clamp(1, 4)
                    }
                }
                b"endbfchar" => {
                    for p in stack.as_chunks::<2>().0 {
                        self.map.insert(code(&s(&p[0])), utf16(&s(&p[1])));
                    }
                }
                b"endbfrange" => {
                    for p in stack.as_chunks::<3>().0 {
                        let (a, z) = (code(&s(&p[0])), code(&s(&p[1])));
                        match &p[2] {
                            Obj::List(v) => {
                                for (i, x) in v.iter().enumerate().take(65536) {
                                    self.map.insert(a.saturating_add(i as u32), utf16(&s(x)));
                                }
                            }
                            x => {
                                let t = s(x);
                                if t.len() == 2 && z >= a {
                                    self.ranges.push((a, z, code(&t)))
                                } else if z >= a {
                                    // 마지막 글자만 하나씩 늘어난다.
                                    for i in 0..(z - a + 1).min(256) {
                                        let mut t = t.clone();
                                        if let Some(c) = t.last_mut() {
                                            *c = c.wrapping_add(i as u8)
                                        }
                                        self.map.insert(a + i, utf16(&t));
                                    }
                                }
                            }
                        }
                    }
                }
                _ => (),
            }
            stack.clear()
        }
    }
    /// 글자와, 알 수 없는 번호가 있었는지.
    fn read(&self, b: &[u8]) -> (String, bool) {
        let has = !self.map.is_empty() || !self.ranges.is_empty();
        let mut out = String::new();
        let mut lost = false;
        if !has {
            return match self.way {
                Way::Unknown => (out, !b.is_empty()),
                Way::Utf16 => (utf16(b), false),
                Way::Korean => (crate::query::korean(b), false),
                Way::Latin => (b.iter().map(|&c| latin(c)).collect(), false),
            };
        }
        for c in b.chunks(self.width.max(1)) {
            let n = code(c);
            if let Some(s) = self.map.get(&n) {
                out += s
            } else if let Some(r) = self.ranges.iter().find(|r| r.0 <= n && n <= r.1) {
                out.push(char::from_u32(r.2 + n - r.0).unwrap_or('\u{fffd}'))
            } else if self.way == Way::Latin && c.len() == 1 {
                out.push(latin(c[0]))
            } else {
                lost = true
            }
        }
        (out, lost)
    }
}

impl Paper<'_> {
    fn font(&mut self, d: &Dict) -> Font {
        let mut f = Font::default();
        let composite = self.get(d, b"Subtype").name() == Some(b"Type0");
        let enc = self.get(d, b"Encoding");
        f.width = if composite { 2 } else { 1 };
        if let Obj::Name(n) = &enc {
            f.way = if n.starts_with(b"UniKS-U") {
                Way::Utf16
            } else if n.starts_with(b"KSC") || n.starts_with(b"KSCms") {
                f.width = 0;
                Way::Korean
            } else if composite {
                Way::Unknown
            } else {
                Way::Latin
            }
        } else if !composite {
            f.way = Way::Latin;
            if let Obj::Dict(e) = &enc
                && let Obj::List(v) = self.get(e, b"Differences")
            {
                let mut at = 0;
                for x in v.iter() {
                    match x {
                        Obj::Num(n) => at = *n as u32,
                        Obj::Name(n) => {
                            if let Some(s) = glyph(n) {
                                f.map.insert(at, s);
                            }
                            at += 1
                        }
                        _ => (),
                    }
                }
            }
        }
        if let Some(Obj::Ref(id)) = d.get(&b"ToUnicode"[..])
            && let Some(b) = self.data(*id)
        {
            f.cmap(&b);
            if f.width == 0 {
                f.width = 2
            }
        }
        f
    }
}
fn glyph(n: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(n).ok()?;
    if s.len() == 1 {
        return Some(s.into());
    }
    if let Some(h) = s.strip_prefix("uni").or(s.strip_prefix('u'))
        && let Some(c) = u32::from_str_radix(h.get(..4)?, 16)
            .ok()
            .and_then(char::from_u32)
    {
        return Some(c.into());
    }
    Some(
        match s {
            "space" => " ",
            "period" => ".",
            "comma" => ",",
            "hyphen" | "minus" => "-",
            "colon" => ":",
            "semicolon" => ";",
            "slash" => "/",
            "parenleft" => "(",
            "parenright" => ")",
            "zero" => "0",
            "one" => "1",
            "two" => "2",
            "three" => "3",
            "four" => "4",
            "five" => "5",
            "six" => "6",
            "seven" => "7",
            "eight" => "8",
            "nine" => "9",
            "fi" => "fi",
            "fl" => "fl",
            "ff" => "ff",
            "ffi" => "ffi",
            "quoteright" => "’",
            "quoteleft" => "‘",
            _ => return None,
        }
        .into(),
    )
}

/// 글자 자리. 줄이 바뀌었는지와 띄어야 하는지만 본다.
struct Pen<'a> {
    out: &'a mut dyn FnMut(&str),
    line: String,
    m: [f64; 6],
    size: f64,
    lead: f64,
    /// 마지막 글자가 끝난 자리.
    end: Option<(f64, f64)>,
}
impl Pen<'_> {
    fn flush(&mut self) {
        if !self.line.trim().is_empty() {
            (self.out)(&self.line)
        }
        self.line.clear();
        self.end = None
    }
    fn shift(&mut self, x: f64, y: f64) {
        self.m[4] += x * self.m[0] + y * self.m[2];
        self.m[5] += x * self.m[1] + y * self.m[3]
    }
    fn put(&mut self, s: &str) {
        let (sx, sy) = (
            self.m[0].hypot(self.m[1]) * self.size,
            self.m[2].hypot(self.m[3]) * self.size,
        );
        let at = (self.m[4], self.m[5]);
        if let Some(e) = self.end {
            if (e.1 - at.1).abs() > sy.abs() * 0.5 {
                self.flush()
            } else if at.0 - e.0 > sx * 0.18 || e.0 - at.0 > sx * 3. {
                self.line.push(' ')
            }
        }
        self.line += s;
        let w: f64 = s
            .chars()
            .map(|c| match c {
                ' ' | 'i' | 'l' | 'j' | '.' | ',' | '\'' | '(' | ')' => 0.3,
                _ if c.is_ascii_uppercase() => 0.68,
                _ if c.is_ascii() => 0.54,
                _ => 0.96,
            })
            .sum();
        self.shift(w * self.size, 0.);
        self.end = Some((self.m[4], self.m[5]));
        if self.line.len() > 8000 {
            self.flush()
        }
    }
}

type Fonts = HashMap<Vec<u8>, Rc<Font>>;
impl Paper<'_> {
    fn draw(
        &mut self,
        data: &[u8],
        res: Option<Rc<Dict>>,
        pen: &mut Pen,
        cache: &mut HashMap<u32, Rc<Font>>,
        depth: usize,
        steps: &mut usize,
    ) {
        let mut fonts = Fonts::new();
        if let Some(d) = res.as_ref().and_then(|r| self.dict(r, b"Font")) {
            for (k, v) in d.iter() {
                let f = match v {
                    Obj::Ref(n) if cache.contains_key(n) => cache[n].clone(),
                    _ => {
                        let Obj::Dict(d) = self.open_ref(v) else {
                            continue;
                        };
                        let f = Rc::new(self.font(&d));
                        if let Obj::Ref(n) = v {
                            cache.insert(*n, f.clone());
                        }
                        f
                    }
                };
                fonts.insert(k.clone(), f);
            }
        }
        let mut l = Lex { b: data, p: 0 };
        let mut args: Vec<Obj> = vec![];
        let mut font: Option<Rc<Font>> = None;
        let mut base = pen.m;
        while let Some(o) = l.next(0) {
            let Obj::Word(w) = o else {
                args.push(o);
                if args.len() > 64 {
                    args.remove(0);
                }
                continue;
            };
            *steps += 1;
            if *steps > 6_000_000 {
                return;
            }
            let n = |i: usize| {
                args.len()
                    .checked_sub(i)
                    .and_then(|i| args[i].num())
                    .unwrap_or(0.)
            };
            let show = |s: &Obj, pen: &mut Pen, lost: &mut bool| match s {
                Obj::Str(b) => {
                    let (t, bad) = font.as_ref().map_or((String::new(), true), |f| f.read(b));
                    *lost |= bad;
                    if !t.is_empty() {
                        pen.put(&t)
                    }
                }
                Obj::Num(n) => pen.shift(-n / 1000. * pen.size, 0.),
                _ => (),
            };
            match &w[..] {
                b"BT" => {
                    base = [1., 0., 0., 1., 0., 0.];
                    pen.m = base
                }
                b"Tf" => {
                    pen.size = n(1);
                    font = args
                        .len()
                        .checked_sub(2)
                        .and_then(|i| args[i].name())
                        .and_then(|k| fonts.get(k).cloned())
                }
                b"TL" => pen.lead = n(1),
                b"Tm" => {
                    base = [n(6), n(5), n(4), n(3), n(2), n(1)];
                    pen.m = base
                }
                b"Td" | b"TD" | b"T*" => {
                    let (x, y) = if w == b"T*" {
                        (0., -pen.lead)
                    } else {
                        (n(2), n(1))
                    };
                    if w == b"TD" {
                        pen.lead = -y
                    }
                    pen.m = base;
                    pen.shift(x, y);
                    base = pen.m
                }
                b"Tj" => {
                    if let Some(s) = args.last() {
                        show(s, pen, &mut self.lost)
                    }
                }
                b"'" | b"\"" => {
                    pen.m = base;
                    pen.shift(0., -pen.lead);
                    base = pen.m;
                    if let Some(s) = args.last() {
                        show(s, pen, &mut self.lost)
                    }
                }
                b"TJ" => {
                    if let Some(Obj::List(v)) = args.last() {
                        for x in v.iter() {
                            show(x, pen, &mut self.lost)
                        }
                    }
                }
                b"Do" if depth < 6 => {
                    let form = res
                        .as_ref()
                        .and_then(|r| self.dict(r, b"XObject"))
                        .and_then(|x| x.get(args.last()?.name()?).cloned());
                    if let Some(Obj::Ref(id)) = form
                        && let Obj::Dict(d) = self.open_ref(&Obj::Ref(id))
                        && self.get(&d, b"Subtype").name() == Some(b"Form")
                        && let Some(b) = self.data(id)
                    {
                        pen.flush();
                        let own = self.dict(&d, b"Resources").or_else(|| res.clone());
                        self.draw(&b, own, pen, cache, depth + 1, steps);
                        pen.flush()
                    }
                }
                b"ID" => {
                    // 글 속에 끼어 있는 그림은 건너뛴다.
                    let mut p = l.p;
                    while let Some(e) = find(data, b"EI", p) {
                        p = e + 2;
                        if blank(data[e - 1]) && data.get(p).is_none_or(|&c| blank(c)) {
                            break;
                        }
                    }
                    l.p = p.max(l.p)
                }
                _ => (),
            }
            args.clear()
        }
    }
}

/// 쪽마다 번호를 알리고 줄마다 글을 넘긴다. `go`가 거짓이면 그만 읽는다.
pub fn read(
    b: &[u8],
    page: &mut dyn FnMut(usize),
    line: &mut dyn FnMut(&str),
    full: &dyn Fn() -> bool,
) -> Result<bool, State> {
    let head = &b[..b.len().min(1024)];
    find(head, b"%PDF-", 0).ok_or(State::Broken)?;
    let mut p = Paper::open(b)?;
    // 쪽 순서는 문서의 나무를 따르고, 나무가 깨졌으면 번호 순으로 읽는다.
    let typed = |p: &Paper, t: &[u8]| {
        let mut v = p
            .all
            .iter()
            .filter(|(_, i)| {
                matches!(&i.v, Obj::Dict(d) if d.get(&b"Type"[..]).and_then(Obj::name) == Some(t))
            })
            .map(|x| *x.0)
            .collect::<Vec<_>>();
        v.sort();
        v
    };
    let mut pages: Vec<(Rc<Dict>, Option<Rc<Dict>>)> = vec![];
    let root = typed(&p, b"Catalog").into_iter().rev().find_map(|id| {
        let Obj::Dict(d) = &p.all[&id].v else {
            return None;
        };
        d.get(&b"Pages"[..]).cloned()
    });
    let mut seen = std::collections::HashSet::new();
    let mut stack = root.map(|r| vec![(r, None, 0)]).unwrap_or_default();
    while let Some((o, res, depth)) = stack.pop() {
        if let Obj::Ref(n) = o
            && !seen.insert(n)
        {
            continue;
        }
        let Obj::Dict(d) = p.open_ref(&o) else {
            continue;
        };
        let res = p.dict(&d, b"Resources").or(res);
        if let Obj::List(kids) = p.get(&d, b"Kids") {
            if depth < 40 {
                for k in kids.iter().rev() {
                    stack.push((k.clone(), res.clone(), depth + 1))
                }
            }
        } else {
            pages.push((d, res))
        }
        if pages.len() >= PAGES {
            break;
        }
    }
    if pages.is_empty() {
        for id in typed(&p, b"Page").into_iter().take(PAGES) {
            if let Obj::Dict(d) = p.all[&id].v.clone() {
                let res = p.dict(&d, b"Resources");
                pages.push((d, res))
            }
        }
    }
    if pages.is_empty() {
        return Err(State::Broken);
    }
    let cut = pages.len() >= PAGES;
    let (mut cache, mut steps, mut any) = (HashMap::new(), 0, false);
    let order = BTreeMap::from_iter(pages.into_iter().enumerate());
    for (i, (d, res)) in order {
        if full() {
            return Ok(true);
        }
        page(i + 1);
        let mut data = vec![];
        let parts = match d.get(&b"Contents"[..]) {
            Some(Obj::Ref(n)) => match p.open_ref(&Obj::Ref(*n)) {
                Obj::List(v) => v.to_vec(),
                _ => vec![Obj::Ref(*n)],
            },
            Some(Obj::List(v)) => v.to_vec(),
            _ => vec![],
        };
        for c in parts {
            if let Obj::Ref(n) = c
                && let Some(b) = p.data(n)
            {
                data.extend(b);
                data.push(b'\n')
            }
        }
        let mut told = |s: &str| {
            any = true;
            line(s)
        };
        let mut pen = Pen {
            out: &mut told,
            line: String::new(),
            m: [1., 0., 0., 1., 0., 0.],
            size: 1.,
            lead: 0.,
            end: None,
        };
        p.draw(&data, res, &mut pen, &mut cache, 0, &mut steps);
        pen.flush();
        if steps > 6_000_000 {
            return Ok(true);
        }
    }
    if !any {
        return Err(if p.lost {
            State::Unsupported
        } else {
            State::Image
        });
    }
    Ok(cut || p.left < 1 << 20)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lines(b: &[u8]) -> Result<Vec<String>, State> {
        let out = std::cell::RefCell::new(vec![]);
        read(
            b,
            &mut |n| out.borrow_mut().push(format!("#{n}")),
            &mut |s| out.borrow_mut().push(s.into()),
            &|| false,
        )?;
        Ok(out.take())
    }
    fn z(b: &[u8]) -> Vec<u8> {
        let mut o = vec![];
        flate2::read::ZlibEncoder::new(b, flate2::Compression::fast())
            .read_to_end(&mut o)
            .unwrap();
        o
    }
    fn obj(out: &mut Vec<u8>, id: u32, dict: &str, data: Option<&[u8]>) {
        out.extend(format!("{id} 0 obj\n").bytes());
        match data {
            Some(d) => {
                out.extend(format!("<<{dict}/Length {}>>\nstream\r\n", d.len()).bytes());
                out.extend(d);
                out.extend(b"\nendstream")
            }
            None => out.extend(format!("<<{dict}>>").bytes()),
        }
        out.extend(b"\nendobj\n")
    }
    fn modern() -> Vec<u8> {
        let mut b = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
        // 객체 묶음 안에 나무, 쪽, 글꼴이 있다. 요즘 PDF의 보통 모양이다.
        let inner = [
            (1, "<</Type/Catalog/Pages 2 0 R/OpenAction[3 0 R/Fit]>>"),
            (
                2,
                "<</Type/Pages/Kids[3 0 R 7 0 R]/Count 2/Resources<</Font<</F1 4 0 R>>/XObject<</X 9 0 R>>>>>>",
            ),
            (
                3,
                "<</Type/Page/Parent 2 0 R/Contents 5 0 R/Annots[<</A<</S/URI/URI(http://x)>>>>]>>",
            ),
            (
                4,
                "<</Type/Font/Subtype/Type0/Encoding/Identity-H/ToUnicode 6 0 R>>",
            ),
            (7, "<</Type/Page/Parent 2 0 R/Contents[8 0 R]>>"),
        ];
        let (mut head, mut body) = (String::new(), String::new());
        for (id, s) in inner {
            head += &format!("{id} {} ", body.len());
            body += s;
            body.push(' ')
        }
        let pack = z((head.clone() + &body).as_bytes());
        obj(
            &mut b,
            20,
            &format!("/Type/ObjStm/N 5/First {}/Filter/FlateDecode", head.len()),
            Some(&pack),
        );
        // 도커를 배운다 / 둘째 줄
        let map = b"1 begincodespacerange <0000><ffff> endcodespacerange 2 beginbfchar <0001><B3C4> <0002><CEE4> endbfchar 1 beginbfrange <0003><0003><B97C> <0010><0012>[<BC30><C6B4><B2E4>] endbfrange";
        obj(&mut b, 6, "/Filter/FlateDecode", Some(&z(map)));
        let text = b"q BT /F1 12 Tf 1 0 0 1 50 700 Tm [<00010002>-10<0003>-400<0010>]TJ <0011>Tj 0 -20 Td <00120012>Tj ET Q BT /F1 12 Tf 50 600 Td <0001> Tj 11.6 0 Td <0002> Tj ET";
        obj(&mut b, 5, "/Filter/FlateDecode", Some(&z(text)));
        obj(
            &mut b,
            8,
            "",
            Some(b"/X Do BI /W 1 /H 1 ID \x00(\xff EI BT ET"),
        );
        obj(
            &mut b,
            9,
            "/Type/XObject/Subtype/Form",
            Some(b"BT /F1 9 Tf <00120003>Tj ET"),
        );
        b.extend(b"startxref\n0\n%%EOF");
        b
    }
    #[test]
    fn modern_files_are_read() {
        assert_eq!(
            lines(&modern()).unwrap(),
            ["#1", "도커를 배운", "다다", "도커", "#2", "다를"]
        );
    }
    #[test]
    fn plain_fonts_locks_and_scans() {
        let page = |font: &str, text: &[u8], more: &str| {
            let mut b = b"%PDF-1.4\n".to_vec();
            obj(&mut b, 1, "/Type/Catalog/Pages 2 0 R", None);
            obj(&mut b, 2, "/Type/Pages/Kids[3 0 R]", None);
            obj(
                &mut b,
                3,
                &format!("/Type/Page/Contents 4 0 R/Resources<</Font<</F {font}>>>>"),
                None,
            );
            obj(&mut b, 4, "", Some(text));
            b.extend(format!("trailer <</Root 1 0 R{more}>>\n%%EOF").bytes());
            b
        };
        let t = b"BT /F 10 Tf (Docker \\(3\\) \\101) Tj ET";
        assert_eq!(
            lines(&page(
                "<</Subtype/TrueType/Encoding/WinAnsiEncoding>>",
                t,
                ""
            ))
            .unwrap()[1],
            "Docker (3) A"
        );
        let k = b"BT /F 10 Tf <b5b5c4bf> Tj ET";
        assert_eq!(
            lines(&page("<</Subtype/Type0/Encoding/KSCms-UHC-H>>", k, "")).unwrap()[1],
            "도커"
        );
        assert_eq!(
            lines(&page("<</Subtype/Type0/Encoding/Identity-H>>", k, "")),
            Err(State::Unsupported)
        );
        assert_eq!(lines(&page("<<>>", b"q Q", "")), Err(State::Image));
        assert_eq!(
            lines(&page("<<>>", t, "/Encrypt 9 0 R")),
            Err(State::Locked)
        );
        assert_eq!(lines(b"hello"), Err(State::Broken));
    }
    #[test]
    fn hostile_files_end_quickly() {
        let good = modern();
        for n in (0..good.len()).step_by(7) {
            let _ = lines(&good[..n]);
            let mut b = good.clone();
            b[n] ^= 0x15;
            let _ = lines(&b);
        }
        // 자기 자신을 가리키는 나무, 그림, 깊은 괄호, 압축 폭탄.
        let mut b = b"%PDF-1.4\n".to_vec();
        obj(&mut b, 1, "/Type/Catalog/Pages 2 0 R", None);
        obj(&mut b, 2, "/Type/Pages/Kids[2 0 R 3 0 R 3 0 R]", None);
        obj(
            &mut b,
            3,
            "/Type/Page/Contents[4 0 R 5 0 R 5 0 R 5 0 R 5 0 R]/Resources<</XObject<</X 4 0 R>>>>",
            None,
        );
        obj(&mut b, 4, "/Subtype/Form", Some(b"/X Do /X Do /X Do /X Do"));
        let bomb = z(&vec![b' '; 60 << 20]);
        obj(&mut b, 5, "/Filter/FlateDecode", Some(&bomb));
        b.extend(b"6 0 obj ".iter().chain(&vec![b'['; 100_000]));
        let t = std::time::Instant::now();
        assert!(lines(&b).is_err());
        assert!(t.elapsed().as_secs() < 30);
    }
}
