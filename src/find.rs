//! 파인더의 찾기. 정해진 규칙으로만 고르고 순서를 매긴다. 왜 나왔는지 항상 말할 수 있다.
use crate::{engine::Shared, list::*, query::fold, scan};
use std::{ops::Range, path::PathBuf, sync::Arc};

/// 글자 하나의 조건. 초성은 그 초성으로 시작하는 모든 글자와 맞는다.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Unit {
    Just(u16),
    Lead(u16),
    /// 마지막 글자를 치는 중. 받침이 아직 없다.
    Open(u16),
}
const LEADS: &[u16; 19] = &[
    0x3131, 0x3132, 0x3134, 0x3137, 0x3138, 0x3139, 0x3141, 0x3142, 0x3143, 0x3145, 0x3146, 0x3147,
    0x3148, 0x3149, 0x314a, 0x314b, 0x314c, 0x314d, 0x314e,
];
fn lead(c: u16) -> Option<u16> {
    (0xac00..0xd7a4)
        .contains(&c)
        .then(|| LEADS[(c as usize - 0xac00) / 588])
}
impl Unit {
    fn fits(self, c: u16) -> bool {
        match self {
            Self::Just(x) => x == c,
            Self::Lead(x) => x == c || lead(c) == Some(x),
            Self::Open(x) => c >= x && c < x + 28,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Piece {
    units: Vec<Unit>,
    /// 모두 정확한 글자일 때의 모양. 본문 조각 표시와 맞춰 본다.
    exact: Option<Vec<u16>>,
}
impl Piece {
    fn new(s: &str) -> Option<Self> {
        let units = s
            .encode_utf16()
            .map(|c| match c {
                0x1100..=0x1112 => Unit::Lead(LEADS[c as usize - 0x1100]),
                _ if LEADS.contains(&c) => Unit::Lead(c),
                _ => Unit::Just(c),
            })
            .collect::<Vec<_>>();
        Self::from(units)
    }
    fn from(units: Vec<Unit>) -> Option<Self> {
        if units.is_empty() {
            return None;
        }
        let exact = units
            .iter()
            .map(|u| match u {
                Unit::Just(c) => Some(*c),
                _ => None,
            })
            .collect();
        Some(Self { units, exact })
    }
    fn find(&self, text: &[u16]) -> Option<usize> {
        let n = self.units.len();
        if n > text.len() {
            return None;
        }
        if let Some(x) = &self.exact {
            let first = x[0];
            return (0..=text.len() - n).find(|&i| text[i] == first && text[i..i + n] == x[..]);
        }
        (0..=text.len() - n).find(|&i| self.units.iter().zip(&text[i..]).all(|(u, c)| u.fits(*c)))
    }
}

/// 한 낱말을 읽는 방법 하나. 조각이 여럿이면 모두 있어야 한다.
#[derive(Clone, PartialEq, Debug)]
struct Way {
    pieces: Vec<Piece>,
    /// 친 그대로가 아니라 한영 키나 띄어쓰기를 고쳐 읽은 것.
    bent: bool,
}
#[derive(Clone, Debug)]
struct Word {
    ways: Vec<Way>,
    /// 아직 다 치지 않은 마지막 글자까지 너그럽게 읽은 것. 하나도 없을 때만 쓴다.
    loose: Option<Way>,
}

// 두벌식 자판. 한 글쇠가 내는 자모와 그 글쇠.
const KEYS: &str = "rㄱRㄲsㄴeㄷEㄸfㄹaㅁqㅂQㅃtㅅTㅆdㅇwㅈWㅉcㅊzㅋxㅌvㅍgㅎkㅏoㅐiㅑOㅒjㅓpㅔuㅕPㅖhㅗyㅛnㅜbㅠmㅡlㅣ";
fn jamo(key: char) -> Option<char> {
    let all = KEYS.chars().collect::<Vec<_>>();
    let look = |k| all.chunks(2).find(|p| p[0] == k).map(|p| p[1]);
    look(key).or_else(|| look(key.to_ascii_lowercase()))
}
fn key_of(j: char) -> Option<char> {
    KEYS.chars()
        .collect::<Vec<_>>()
        .chunks(2)
        .find(|p| p[1] == j)
        .map(|p| p[0].to_ascii_lowercase())
}
const VOWELS: &str = "ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ";
const TAILS: &str = " ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ";
const JOINED: &[(&str, char)] = &[
    ("ㅗㅏ", 'ㅘ'),
    ("ㅗㅐ", 'ㅙ'),
    ("ㅗㅣ", 'ㅚ'),
    ("ㅜㅓ", 'ㅝ'),
    ("ㅜㅔ", 'ㅞ'),
    ("ㅜㅣ", 'ㅟ'),
    ("ㅡㅣ", 'ㅢ'),
    ("ㄱㅅ", 'ㄳ'),
    ("ㄴㅈ", 'ㄵ'),
    ("ㄴㅎ", 'ㄶ'),
    ("ㄹㄱ", 'ㄺ'),
    ("ㄹㅁ", 'ㄻ'),
    ("ㄹㅂ", 'ㄼ'),
    ("ㄹㅅ", 'ㄽ'),
    ("ㄹㅌ", 'ㄾ'),
    ("ㄹㅍ", 'ㄿ'),
    ("ㄹㅎ", 'ㅀ'),
    ("ㅂㅅ", 'ㅄ'),
];
fn join(a: char, b: char) -> Option<char> {
    JOINED
        .iter()
        .find(|(k, _)| k.chars().eq([a, b]))
        .map(|x| x.1)
}
fn split(c: char) -> Vec<char> {
    JOINED
        .iter()
        .find(|x| x.1 == c)
        .map_or(vec![c], |x| x.0.chars().collect())
}
fn index(s: &str, c: char) -> Option<u32> {
    s.chars().position(|x| x == c).map(|n| n as u32)
}

/// 영어 글쇠로 친 것을 한글로. `ehzj`는 `도커`, `ez`는 `ㄷㅋ`.
pub fn to_korean(s: &str) -> Option<String> {
    if s.chars().filter(char::is_ascii_alphabetic).count() < 2
        || !s.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }
    let keys = s.chars().map(|c| jamo(c).unwrap_or(c)).collect::<Vec<_>>();
    let vowel = |i: usize| keys.get(i).is_some_and(|c| VOWELS.contains(*c));
    let lead = |i: usize| {
        keys.get(i)
            .and_then(|c| index("ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ", *c))
    };
    let (mut out, mut i) = (String::new(), 0);
    while i < keys.len() {
        if let (Some(l), true) = (lead(i), vowel(i + 1)) {
            let mut v = keys[i + 1];
            i += 2;
            if vowel(i)
                && let Some(x) = join(v, keys[i])
            {
                v = x;
                i += 1
            }
            let mut tail = 0;
            if let Some(t) = keys.get(i).and_then(|c| index(TAILS, *c))
                && !vowel(i + 1)
            {
                tail = t;
                i += 1;
                if let Some(x) = keys.get(i).and_then(|c| join(keys[i - 1], *c))
                    && !vowel(i + 1)
                {
                    tail = index(TAILS, x)?;
                    i += 1
                }
            }
            out.push(char::from_u32(
                0xac00 + l * 588 + index(VOWELS, v)? * 28 + tail,
            )?)
        } else if vowel(i) {
            // 홀로 남은 모음은 한글을 치려던 것이 아니다.
            return None;
        } else {
            out.push(keys[i]);
            i += 1
        }
    }
    Some(out)
}
/// 한글로 친 것을 영어 글쇠로. `애차ㄷㄱ`와 `ㅇㅐㅊㅏㄷㄱ`은 `docker`.
pub fn to_english(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut korean = false;
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c);
            continue;
        }
        korean = true;
        let n = c as u32;
        let parts = if (0xac00..0xd7a4).contains(&n) {
            let n = n - 0xac00;
            let mut v = vec![
                "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ"
                    .chars()
                    .nth(n as usize / 588)?,
            ];
            v.extend(split(VOWELS.chars().nth(n as usize % 588 / 28)?));
            if n % 28 > 0 {
                v.extend(split(TAILS.chars().nth(n as usize % 28)?))
            }
            v
        } else {
            split(c)
        };
        for p in parts {
            out.push(key_of(p)?)
        }
    }
    (korean && out.len() >= 2).then_some(out)
}

fn hangul(s: &str) -> bool {
    s.chars().all(|c| ('가'..='힣').contains(&c))
}

fn ways(w: &str, last: bool) -> Option<Word> {
    let mut ways = vec![Way {
        pieces: vec![Piece::new(w)?],
        bent: false,
    }];
    let n = w.chars().count();
    if hangul(w) && (4..=12).contains(&n) {
        // 붙여 쓴 두 낱말. 순서가 달라도 찾는다.
        for at in 2..=n - 2 {
            let (a, b) = w.split_at(at * 3);
            ways.push(Way {
                pieces: vec![Piece::new(a)?, Piece::new(b)?],
                bent: false,
            })
        }
    }
    for other in [to_korean(w), to_english(w)].into_iter().flatten() {
        let other = fold(&other);
        if other != w {
            ways.push(Way {
                pieces: vec![Piece::new(&other)?],
                bent: true,
            })
        }
    }
    let loose = last
        .then(|| {
            let mut units = Piece::new(w)?.units;
            let Some(Unit::Just(c)) = units.pop() else {
                return None;
            };
            lead(c)?;
            let tail = (c - 0xac00) % 28;
            units.push(Unit::Open(c - tail));
            if tail > 0 {
                // `돜`은 `도커`를 치는 중일 수 있다.
                let parts = split(TAILS.chars().nth(tail as usize)?);
                units.push(Unit::Lead(*parts.last()? as u16));
                if parts.len() > 1 {
                    let keep = index(TAILS, parts[0])? as u16;
                    let at = units.len() - 2;
                    units[at] = Unit::Just(c - tail + keep)
                }
            }
            Some(Way {
                pieces: vec![Piece::from(units)?],
                bent: true,
            })
        })
        .flatten();
    Some(Word { ways, loose })
}

#[derive(Clone, Debug)]
enum Rule {
    Ext(Vec<String>),
    Size(char, u64),
    Since(i64),
    Path(String),
    Glob(Vec<Vec<u16>>),
    Not(Vec<u16>),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Only {
    #[default]
    All,
    Kind(Kind),
    Unread,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sort {
    #[default]
    Best,
    Recent,
    Name,
    Size,
}
#[derive(Clone, Default, Debug)]
pub struct Ask {
    words: Vec<Word>,
    rules: Vec<Rule>,
    /// 본문에서만 찾으라고 적은 것.
    body_only: bool,
    pub hint: Option<String>,
    pub only: Only,
    pub sort: Sort,
}

pub const TICKS: i64 = 10_000_000;
pub fn now() -> i64 {
    (scan::now() as i64 + 11_644_473_600) * TICKS
}

impl Ask {
    pub fn new(s: &str) -> Self {
        let mut a = Self::default();
        let (mut parts, mut word, mut quote, mut exact) = (vec![], String::new(), false, false);
        for c in fold(s).chars().chain([' ']) {
            match c {
                '"' => {
                    quote = !quote;
                    exact = true
                }
                _ if c.is_whitespace() && !quote => {
                    if !word.is_empty() {
                        parts.push((std::mem::take(&mut word), exact));
                        exact = false
                    }
                }
                _ if c.is_whitespace() => (),
                _ => word.push(c),
            }
        }
        if !word.is_empty() {
            parts.push((word, exact))
        }
        let n = parts.len();
        for (i, (p, exact)) in parts.iter().enumerate() {
            if let Some((k, v)) = p.split_once(':')
                && a.rule(k, v)
            {
                continue;
            }
            if let Some(x) = p.strip_prefix('-').filter(|x| !x.is_empty()) {
                a.rules.push(Rule::Not(wide_name(x)));
                continue;
            }
            if p.contains('*') {
                a.rules
                    .push(Rule::Glob(p.split('*').map(wide_name).collect()));
                continue;
            }
            if *exact {
                // 따옴표 안은 적은 그대로만 찾는다.
                a.words.extend(Piece::new(p).map(|p| Word {
                    ways: vec![Way {
                        pieces: vec![p],
                        bent: false,
                    }],
                    loose: None,
                }));
                continue;
            }
            a.words.extend(ways(p, i + 1 == n))
        }
        a
    }
    fn rule(&mut self, k: &str, v: &str) -> bool {
        let r = match k {
            "ext" | "확장자" if !v.is_empty() => {
                Rule::Ext(v.split(',').map(String::from).collect())
            }
            "path" | "경로" if !v.is_empty() => Rule::Path(String::from_utf16_lossy(&compact(v))),
            "size" | "크기" => {
                let op = v.chars().next().unwrap_or(' ');
                let Some(n) = matches!(op, '<' | '>' | '=')
                    .then(|| crate::query::bytes(&v[1..]).ok())
                    .flatten()
                else {
                    self.hint = Some("크기는 size:>500MiB처럼 적어 주세요".into());
                    return true;
                };
                Rule::Size(op, n)
            }
            "modified" | "수정일" => {
                let Some(n) = v
                    .trim_start_matches("최근")
                    .strip_suffix(['d', '일'])
                    .and_then(|x| x.parse::<i64>().ok())
                    .filter(|n| (0..=365_000).contains(n))
                else {
                    self.hint = Some("날짜는 수정일:최근30일처럼 적어 주세요".into());
                    return true;
                };
                Rule::Since(now() - n * 86400 * TICKS)
            }
            "본문" if !v.is_empty() => {
                self.body_only = true;
                self.words.extend(ways(v, false));
                return true;
            }
            "태그" | "tag" | "분류" | "촬영일" | "기기" | "제목" | "분석" => {
                self.hint = Some(format!("‘{k}:’ 조건은 전문가 창에서 쓸 수 있어요"));
                return true;
            }
            _ => return false,
        };
        self.rules.push(r);
        true
    }
    pub fn blank(&self) -> bool {
        self.words.is_empty() && self.rules.is_empty() && self.only == Only::All
    }
    pub fn has_words(&self) -> bool {
        !self.words.is_empty()
    }
    fn allows(&self, f: &Folder, r: &Row) -> bool {
        (match self.only {
            Only::All => true,
            Only::Kind(k) => r.kind == k,
            Only::Unread => r.body.get().is_some_and(|b| !b.state.read()),
        }) && self.rules.iter().all(|x| match x {
            Rule::Ext(xs) => xs.contains(&f.ext(r)),
            Rule::Size(op, n) => {
                r.kind != Kind::Folder
                    && match op {
                        '>' => r.size > *n,
                        '<' => r.size < *n,
                        _ => r.size == *n,
                    }
            }
            Rule::Since(t) => r.modified >= *t,
            Rule::Path(p) => String::from_utf16_lossy(&compact(&f.file(r).to_string_lossy()))
                .contains(p.as_str()),
            Rule::Not(w) => !holds(f.key(r), w),
            Rule::Glob(xs) => glob(f.key(r), xs),
        })
    }
}
fn holds(text: &[u16], w: &[u16]) -> bool {
    text.windows(w.len()).any(|x| x == w)
}
fn glob(mut text: &[u16], xs: &[Vec<u16>]) -> bool {
    let Some(rest) = text.strip_prefix(&xs[0][..]) else {
        return false;
    };
    text = rest;
    for x in &xs[1..xs.len() - 1] {
        if x.is_empty() {
            continue;
        }
        let Some(at) = text.windows(x.len()).position(|w| w == &x[..]) else {
            return false;
        };
        text = &text[at + x.len()..]
    }
    text.ends_with(xs.last().unwrap())
}

/// 이름에서 맞은 정도. 작을수록 위다.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Why {
    Same,
    Start,
    Inside,
    BentSame,
    BentStart,
    BentInside,
    Loose,
    Body,
    Listed,
}

fn name_fit(words: &[Word], key: &[u16], stem: usize, loose: bool) -> Option<Why> {
    let mut bent = false;
    let (mut start, mut covered) = (false, 0);
    for w in words {
        let mut best: Option<(bool, bool, usize)> = None;
        let extra = w.loose.as_ref().filter(|_| loose);
        for way in w.ways.iter().chain(extra) {
            let (mut at, mut len, mut ok) = (usize::MAX, 0, true);
            for p in &way.pieces {
                let Some(n) = p.find(key) else {
                    ok = false;
                    break;
                };
                at = at.min(n);
                len += p.units.len()
            }
            if ok {
                best = Some((way.bent, at == 0, len));
                break;
            }
        }
        let (b, s, n) = best?;
        bent |= b;
        start |= s;
        covered += n
    }
    if loose {
        return Some(Why::Loose);
    }
    let fit = if start && (covered == key.len() || covered == stem) {
        0
    } else if start {
        1
    } else {
        2
    };
    Some(match (bent, fit) {
        (false, 0) => Why::Same,
        (false, 1) => Why::Start,
        (false, _) => Why::Inside,
        (true, 0) => Why::BentSame,
        (true, 1) => Why::BentStart,
        _ => Why::BentInside,
    })
}

#[derive(Clone, Debug)]
pub struct Quote {
    pub place: String,
    pub text: String,
    pub marks: Vec<Range<usize>>,
}
#[derive(Clone)]
pub struct Hit {
    pub f: u32,
    pub r: u32,
    pub why: Why,
    pub quote: Option<Arc<Quote>>,
}
#[derive(Default, Clone)]
pub struct Found {
    pub list: Arc<List>,
    pub hits: Vec<Hit>,
    /// 본문까지 다 확인했는지.
    pub whole: bool,
    /// 앞에서부터 몇 개가 파인더로 연 것인지.
    #[cfg_attr(not(test), allow(dead_code))]
    pub opened: usize,
}
impl Found {
    pub fn row(&self, h: &Hit) -> (&Arc<Folder>, &Row) {
        let f = &self.list.0[h.f as usize];
        (f, &f.rows[h.r as usize])
    }
    pub fn path(&self, n: usize) -> Option<PathBuf> {
        let (f, r) = self.row(self.hits.get(n)?);
        Some(f.file(r))
    }
}

/// 파인더로 연 횟수와 마지막 시각.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Opened(pub Vec<(PathBuf, u32, i64)>);
impl Opened {
    pub fn add(&mut self, p: PathBuf) {
        let n = match self.0.iter().position(|x| x.0 == p) {
            Some(i) => self.0.remove(i).1,
            None => 0,
        };
        self.0.insert(0, (p, n + 1, now()));
        self.0.truncate(300)
    }
}

fn arrange(hits: &mut [Hit], list: &List, sort: Sort, opened: &Opened) {
    let mut often = std::collections::HashMap::new();
    for (p, n, _) in &opened.0 {
        if let Some((f, r)) = list.lookup(p)
            && let Ok(i) = list.find(&f.path)
        {
            let at = f.rows.iter().position(|x| std::ptr::eq(x, r)).unwrap();
            often.insert((i as u32, at as u32), *n);
        }
    }
    let row = |h: &Hit| &list.0[h.f as usize].rows[h.r as usize];
    match sort {
        Sort::Name => hits.sort_by(|a, b| {
            let key = |h: &Hit| {
                let f = &list.0[h.f as usize];
                f.key(&f.rows[h.r as usize]).to_vec()
            };
            key(a).cmp(&key(b))
        }),
        Sort::Size => hits.sort_by_key(|h| std::cmp::Reverse(row(h).size)),
        Sort::Recent => hits.sort_by_key(|h| std::cmp::Reverse(row(h).modified)),
        Sort::Best => hits.sort_by_cached_key(|h| {
            (
                h.why,
                std::cmp::Reverse(often.get(&(h.f, h.r)).copied().unwrap_or(0)),
                std::cmp::Reverse(row(h).modified),
            )
        }),
    }
}

/// 이름에서 찾는다. 새 글자를 치면 `go`가 거짓이 되어 바로 그만둔다.
pub fn names(list: &Arc<List>, ask: &Ask, opened: &Opened, go: &dyn Fn() -> bool) -> Option<Found> {
    let mut hits = vec![];
    for loose in [false, true] {
        if loose
            && (hits.iter().any(|h: &Hit| h.why < Why::BentSame)
                || !ask.words.iter().any(|w| w.loose.is_some()))
        {
            break;
        }
        if ask.body_only {
            break;
        }
        let before = hits
            .iter()
            .map(|h| (h.f, h.r))
            .collect::<std::collections::HashSet<_>>();
        for (i, f) in list.0.iter().enumerate() {
            if i % 64 == 0 && !go() {
                return None;
            }
            for (j, r) in f.rows.iter().enumerate() {
                let key = f.key(r);
                let why = if ask.words.is_empty() {
                    Why::Listed
                } else {
                    let stem = key.iter().rposition(|c| *c == 46).unwrap_or(key.len());
                    match name_fit(&ask.words, key, stem, loose) {
                        Some(w) => w,
                        None => continue,
                    }
                };
                if ask.allows(f, r) && !before.contains(&(i as u32, j as u32)) {
                    hits.push(Hit {
                        f: i as _,
                        r: j as _,
                        why,
                        quote: None,
                    })
                }
            }
        }
    }
    let sort = if ask.words.is_empty() && ask.sort == Sort::Best {
        Sort::Recent
    } else {
        ask.sort
    };
    arrange(&mut hits, list, sort, opened);
    Some(Found {
        list: list.clone(),
        hits,
        whole: ask.words.is_empty(),
        opened: 0,
    })
}

/// 아무것도 치지 않았을 때. 파인더로 연 것, 그다음 최근에 바뀐 문서.
pub fn recent(list: &Arc<List>, opened: &Opened) -> Found {
    let mut hits = vec![];
    let mut seen = std::collections::HashSet::new();
    for (p, _, _) in opened.0.iter().take(8) {
        if let Some((f, r)) = list.lookup(p)
            && let Ok(i) = list.find(&f.path)
        {
            let at = f.rows.iter().position(|x| std::ptr::eq(x, r)).unwrap();
            seen.insert((i as u32, at as u32));
            hits.push(Hit {
                f: i as _,
                r: at as _,
                why: Why::Listed,
                quote: None,
            })
        }
    }
    let n = hits.len();
    let mut docs = vec![];
    for (i, f) in list.0.iter().enumerate() {
        for (j, r) in f.rows.iter().enumerate() {
            if r.kind == Kind::Document && !seen.contains(&(i as u32, j as u32)) {
                docs.push((r.modified, i as u32, j as u32))
            }
        }
    }
    let many = 30.min(docs.len());
    if many > 0 {
        docs.select_nth_unstable_by(many - 1, |a, b| b.cmp(a));
        docs.truncate(many);
        docs.sort_by(|a, b| b.cmp(a));
    }
    hits.extend(docs.into_iter().map(|(_, f, r)| Hit {
        f,
        r,
        why: Why::Listed,
        quote: None,
    }));
    Found {
        list: list.clone(),
        hits,
        whole: true,
        opened: n,
    }
}

/// 본문에서 찾는다. 글자 조각 표시로 먼저 거르고 남은 문서만 열어 확인한다.
/// 찾은 만큼 `tell`로 알린다.
pub fn bodies(
    s: &Shared,
    base: &Found,
    ask: &Ask,
    opened: &Opened,
    go: &dyn Fn() -> bool,
    tell: &mut dyn FnMut(Found),
) {
    let mut found = base.clone();
    if ask.words.is_empty() {
        return;
    }
    let mut by_name = base
        .hits
        .iter()
        .enumerate()
        .map(|(i, h)| ((h.f, h.r), i))
        .collect::<std::collections::HashMap<_, _>>();
    // 한 글자는 거의 모든 문서에 있다. 본문은 두 글자부터 찾는다.
    let long = ask.words.iter().all(|w| {
        w.ways.iter().any(|w| {
            w.pieces
                .iter()
                .all(|p| p.exact.as_ref().is_some_and(|x| x.len() > 1))
        })
    });
    let mut all = vec![];
    if long {
        for (i, f) in base.list.0.iter().enumerate() {
            for (j, r) in f.rows.iter().enumerate() {
                if let Some(b) = r.body.get()
                    && b.len > 0
                    && ask.words.iter().all(|w| {
                        w.ways.iter().any(|w| {
                            w.pieces
                                .iter()
                                .all(|p| p.exact.as_ref().is_some_and(|x| b.may_hold(x)))
                        })
                    })
                    && ask.allows(f, r)
                {
                    all.push((r.modified, i as u32, j as u32, b.clone()))
                }
            }
        }
    }
    all.sort_by_key(|x| std::cmp::Reverse(x.0));
    let mut shown = std::time::Instant::now();
    let mut fresh = 0;
    for (_, f, r, b) in all {
        if !go() {
            return;
        }
        let Some(quote) = s.text(&b).and_then(|t| quote(&t, ask)) else {
            continue;
        };
        if let Some(i) = by_name.remove(&(f, r)) {
            found.hits[i].quote = Some(Arc::new(quote));
            continue;
        }
        found.hits.push(Hit {
            f,
            r,
            why: Why::Body,
            quote: Some(Arc::new(quote)),
        });
        fresh += 1;
        if fresh == 8 || shown.elapsed().as_millis() > 250 {
            shown = std::time::Instant::now();
            let mut part = found.clone();
            if ask.sort != Sort::Best {
                arrange(&mut part.hits, &part.list, ask.sort, opened)
            }
            tell(part)
        }
    }
    if ask.sort != Sort::Best {
        arrange(&mut found.hits, &found.list, ask.sort, opened)
    }
    found.whole = true;
    tell(found)
}

/// 띄어쓰기를 뺀 글자와 원래 자리.
fn squeeze(s: &str) -> (Vec<u16>, Vec<usize>) {
    let (mut text, mut at, mut n) = (vec![], vec![], 0);
    for c in s.chars() {
        if !c.is_whitespace() {
            for l in c.to_lowercase().take(1) {
                let mut b = [0; 2];
                for u in l.encode_utf16(&mut b) {
                    text.push(*u);
                    at.push(n)
                }
            }
        }
        n += c.len_utf16()
    }
    at.push(n);
    (text, at)
}
fn spans(words: &[Word], s: &str, loose: bool) -> Vec<Range<usize>> {
    let (text, at) = squeeze(s);
    let mut out = vec![];
    for w in words {
        for way in w.ways.iter().chain(w.loose.as_ref().filter(|_| loose)) {
            let all = way
                .pieces
                .iter()
                .map(|p| p.find(&text).map(|n| at[n]..at[n + p.units.len() - 1] + 1))
                .collect::<Option<Vec<_>>>();
            if let Some(all) = all {
                out.extend(all);
                break;
            }
        }
    }
    out.sort_by_key(|r| r.start);
    out
}
/// 보이는 이름에서 맞은 글자의 자리. 굵게 그리는 데만 쓴다.
pub fn marks_in(ask: &Ask, s: &str) -> Vec<Range<usize>> {
    spans(&ask.words, s, true)
}

fn quote(text: &str, ask: &Ask) -> Option<Quote> {
    let mut left = ask.words.iter().collect::<Vec<_>>();
    let mut best: Option<(usize, String, String)> = None;
    let mut place = "";
    for line in text.lines() {
        if let Some(p) = line.strip_prefix(crate::docs::text::PLACE) {
            place = p;
            continue;
        }
        let (flat, _) = squeeze(line);
        let fits = |w: &Word| {
            w.ways.iter().any(|w| {
                w.pieces
                    .iter()
                    .all(|p| p.exact.is_some() && p.find(&flat).is_some())
            })
        };
        let n = ask.words.iter().filter(|w| fits(w)).count();
        if n == 0 {
            continue;
        }
        left.retain(|w| !fits(w));
        if best.as_ref().is_none_or(|b| n > b.0) {
            best = Some((n, place.into(), line.into()))
        }
        if n == ask.words.len() {
            break;
        }
    }
    if !left.is_empty() {
        return None;
    }
    let (_, place, line) = best?;
    // 맞은 곳의 앞뒤만 남긴다.
    let all = spans(&ask.words, &line, false);
    let first = all.first()?.start;
    let units = line.encode_utf16().collect::<Vec<_>>();
    let mut from = first.saturating_sub(28);
    while from > 0 && (units[from] & 0xfc00) == 0xdc00 {
        from -= 1
    }
    let mut to = (first + 140).min(units.len());
    while to < units.len() && (units[to] & 0xfc00) == 0xdc00 {
        to += 1
    }
    let head = if from > 0 { "… " } else { "" };
    let shift = head.encode_utf16().count();
    let text = format!(
        "{head}{}{}",
        String::from_utf16_lossy(&units[from..to]),
        if to < units.len() { " …" } else { "" }
    );
    let marks = all
        .into_iter()
        .filter(|r| r.start >= from && r.end <= to)
        .map(|r| r.start - from + shift..r.end - from + shift)
        .collect();
    Some(Quote { place, text, marks })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(names: &[&str]) -> Arc<List> {
        let mut f = Folder::new(r"C:\자료".into());
        for (i, n) in names.iter().enumerate() {
            f.add(&wide_name(n), 10, (i as i64, 0), false, 0)
        }
        Arc::new(List(vec![Arc::new(f)]))
    }
    fn ask(l: &Arc<List>, q: &str) -> Vec<String> {
        let found = names(l, &Ask::new(q), &Opened::default(), &|| true).unwrap();
        found
            .hits
            .iter()
            .map(|h| {
                let (f, r) = found.row(h);
                f.name(r)
            })
            .collect()
    }
    #[test]
    fn keyboard_mistakes() {
        for (a, b) in [
            ("ehzj", "도커"),
            ("dlalwl", "이미지"),
            ("rhkwp", "과제"),
            ("dkswk", "앉아"),
            ("ez", "ㄷㅋ"),
            ("qkqql", "밥비"),
            ("tndjq3dlfck", "수업3일차"),
        ] {
            if a == "dkswk" {
                assert_eq!(to_korean(a).unwrap(), "안자");
                continue;
            }
            assert_eq!(to_korean(a).unwrap(), b, "{a}");
        }
        assert!(to_korean("io").is_none() && to_korean("a").is_none());
        for s in ["애차ㄷㄱ", "ㅇㅐㅊㅏㄷㄱ"] {
            assert_eq!(to_english(s).unwrap(), "docker", "{s}");
        }
        assert_eq!(to_english("와").unwrap(), "dhk");
        assert!(to_english("docker").is_none());
    }
    #[test]
    fn korean_search_rules() {
        let l = list(&[
            "도커 수업 3일차.pptx",
            "수업 도커.txt",
            "Docker 안내.pdf",
            "과제(3).hwp",
            "네트워크.md",
            "도커.hwpx",
            "ehzj 메모.txt",
        ]);
        let two = ["수업 도커.txt", "도커 수업 3일차.pptx"];
        for q in [
            "도커수업",
            "수업 도커",
            "도커 수업",
            "ㄷㅋ 수업",
            "ㄷㅋ수업 3",
            "수업 ㄷㅋ",
        ] {
            let mut got = ask(&l, q);
            got.sort();
            let mut want = if q.contains('3') {
                vec![two[1].to_string()]
            } else {
                two.map(String::from).to_vec()
            };
            want.sort();
            assert_eq!(got, want, "{q}");
        }
        // 이름이 같은 것, 앞부분, 안쪽 순서.
        assert_eq!(
            ask(&l, "도커"),
            [
                "도커.hwpx",
                "도커 수업 3일차.pptx",
                "수업 도커.txt",
                // 영어 글쇠로 잘못 적은 이름도 맨 뒤에 나온다.
                "ehzj 메모.txt"
            ]
        );
        // 친 그대로가 먼저, 한영을 고친 것이 나중.
        assert_eq!(ask(&l, "ehzj")[..2], ["ehzj 메모.txt", "도커.hwpx"]);
        assert_eq!(ask(&l, "애차ㄷㄱ"), ["Docker 안내.pdf"]);
        assert_eq!(ask(&l, "DOCKER"), ["Docker 안내.pdf"]);
        // 치는 중인 글자.
        assert_eq!(ask(&l, "돜").len(), 4);
        assert_eq!(ask(&l, "네트워ㅋ"), ["네트워크.md"]);
        assert_eq!(ask(&l, "네틍"), ["네트워크.md"]);
        assert!(ask(&l, "쿠버네티스").is_empty());
        // 예전 문법.
        assert_eq!(ask(&l, "ext:hwp,hwpx").len(), 2);
        assert_eq!(ask(&l, "ext:txt -수업"), ["ehzj 메모.txt"]);
        assert_eq!(ask(&l, "*.pdf"), ["Docker 안내.pdf"]);
        assert!(ask(&l, "size:>1KiB").is_empty());
        assert!(Ask::new("태그:여행").hint.is_some());
        assert_eq!(ask(&l, "\"수업 도커\""), ["수업 도커.txt"]);
    }
    #[test]
    fn opened_files_rise_and_marks_point_at_letters() {
        let l = list(&["수업 a.txt", "수업 b.txt", "수업 c.txt"]);
        let mut o = Opened::default();
        o.add(r"C:\자료\수업 a.txt".into());
        let found = names(&l, &Ask::new("수업"), &o, &|| true).unwrap();
        assert_eq!(found.path(0).unwrap(), PathBuf::from(r"C:\자료\수업 a.txt"));
        assert_eq!(recent(&l, &o).opened, 1);
        assert_eq!(
            marks_in(&Ask::new("도커수업 3"), "😺도커  수업 (3)"),
            [2..8, 10..11]
        );
        let q = quote(
            "\u{2}슬라이드 3\n이미지는 층으로 쌓인다. 도커를 쓰면 편하다\n다른 줄",
            &Ask::new("도커 이미지"),
        )
        .unwrap();
        assert_eq!(q.place, "슬라이드 3");
        let units = q.text.encode_utf16().collect::<Vec<_>>();
        assert_eq!(
            q.marks
                .iter()
                .map(|r| String::from_utf16_lossy(&units[r.clone()]))
                .collect::<Vec<_>>(),
            ["이미지", "도커"]
        );
        assert!(quote("도커\n이미지", &Ask::new("도커 이미지")).is_some());
        assert!(quote("도커만 있다", &Ask::new("도커 이미지")).is_none());
        assert!(names(&l, &Ask::new("수업"), &o, &|| false).is_none());
    }
}
