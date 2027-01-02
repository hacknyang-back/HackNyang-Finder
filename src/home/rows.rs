//! 결과 한 줄과 미리보기를 그린다.
use super::{paint::*, say, seek::Peek};
use crate::{
    find::{Ask, Found, Hit, Quote, Why, marks_in, now},
    list::*,
    shell::{Places, disguise},
};
use std::path::Path;

pub const ROW: f32 = 58.;

/// 긴 이름은 가운데를 줄인다. 끝의 번호와 확장자가 보여야 고를 수 있다.
pub fn middle(s: &str, size: f32, bold: bool, w: f32) -> String {
    if width(s, size, bold) <= w {
        return s.into();
    }
    let c = s.chars().collect::<Vec<_>>();
    let tail = c[c.len().saturating_sub(12)..].iter().collect::<String>();
    let (mut lo, mut hi) = (0, c.len().saturating_sub(12));
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let t = c[..mid].iter().collect::<String>() + "…" + &tail;
        if width(&t, size, bold) <= w {
            lo = mid
        } else {
            hi = mid - 1
        }
    }
    c[..lo].iter().collect::<String>() + "…" + &tail
}

/// 이름이 맞은 것은 이름이 이유다. 본문 때문에 나온 것만 본문을 보인다.
fn quote_of(h: &Hit) -> Option<&Quote> {
    h.quote.as_deref().filter(|_| h.why == Why::Body)
}
/// 화면 읽기 프로그램이 읽는 한 줄. 보이는 것과 같은 내용이다.
pub fn spoken(found: &Found, n: usize, places: &Places) -> String {
    let Some(h) = found.hits.get(n) else {
        return String::new();
    };
    let (f, r) = found.row(h);
    let mut s = format!(
        "{}, {}, {}, {}",
        clean(&f.name(r)),
        r.kind.label(),
        places.say(&f.path),
        say::day(r.modified, now())
    );
    if r.flags & CLOUD != 0 {
        s += ", 아직 PC에 내려받지 않은 파일이에요"
    }
    if let Some(q) = quote_of(h) {
        s += &format!(", 안에 “{}”", clean(&q.text))
    }
    s
}

pub struct Line<'a> {
    pub found: &'a Found,
    pub ask: &'a Ask,
    pub places: &'a Places,
    pub theme: &'a Theme,
    pub n: usize,
    pub picked: bool,
    pub focused: bool,
    pub w: f32,
}
pub fn row(c: &Canvas, l: &Line) {
    let Some(h) = l.found.hits.get(l.n) else {
        return;
    };
    let (f, r) = l.found.row(h);
    let t = l.theme;
    let (text, soft) = if l.picked && t.contrast {
        (t.on_pick, t.on_pick)
    } else {
        (t.text, t.soft)
    };
    if l.picked {
        let a = area(6., 2., l.w - 12., ROW - 4.);
        c.fill(a, 8., t.pick);
        if !t.contrast {
            c.fill(area(6., 14., 3.5, ROW - 28.), 1.75, t.accent)
        }
        if l.focused {
            c.frame(a, 8., 0, t.accent, 1.5)
        }
    }
    c.kind(
        r.kind,
        18.,
        12.,
        t,
        (l.picked && t.contrast).then_some(t.on_pick),
    );
    let left = 64.;
    let mut right = l.w - 20.;
    let date = say::day(r.modified, now());
    let dw = width(&date, 14., false).ceil() + 1.;
    c.text(&date, area(right - dw, 10., dw + 2., 20.), &ink(14., soft));
    right -= dw + 12.;
    let cloudy = r.flags & CLOUD != 0;
    if cloudy {
        right -= 20.;
        c.cloud(right, 12., soft);
        right -= 6.
    }
    let whole = clean(&f.name(r));
    let quote = quote_of(h);
    // 이름과 본문이 함께 맞아도 이름 줄에는 이름만 표시한다.
    let place = places_short(l.places, &f.path);
    let room = right - left;
    let side = if quote.is_some() {
        (width(&place, 14., false) + 16.).min(room * 0.34)
    } else {
        0.
    };
    let name = middle(&whole, 16., true, room - side);
    let marks = marks_in(l.ask, &name);
    let paint = ink(16., text);
    let used = c.marked(
        &name,
        area(left, 7., room - side, 24.),
        &paint,
        &marks,
        if t.contrast { 0 } else { t.accent },
        0,
    );
    if side > 0. {
        c.text(
            &place,
            area(left + used + 10., 9.5, room - used - 10., 20.),
            &ink(14., soft),
        );
    }
    let low = area(left, 31., l.w - 20. - left, 20.);
    if let Some(q) = quote {
        let head = if q.place.is_empty() {
            "안에 “".to_string()
        } else {
            format!("{} · 안에 “", clean(&q.place))
        };
        let s = clean(&q.text);
        // 맞은 말이 한 줄 안에 꼭 보이게 앞을 줄인다.
        let units = s.encode_utf16().collect::<Vec<_>>();
        let first = q.marks.first().map_or(0, |m| m.start);
        let (mut from, shown) = (0, area(low.x, low.y, low.w, low.h));
        let hw = width(&head, 14., false);
        while from < first
            && width(&String::from_utf16_lossy(&units[from..first]), 14., false)
                > (low.w - hw) * 0.45
        {
            from += 4
        }
        let from = from.min(first);
        let body = format!(
            "{head}{}{}”",
            if from > 0 && !s.starts_with('…') || from > 2 {
                "…"
            } else {
                ""
            },
            String::from_utf16_lossy(&units[from..])
        );
        let skip = body.encode_utf16().count() - 1 - (units.len() - from);
        let marks = q
            .marks
            .iter()
            .filter(|m| m.start >= from)
            .map(|m| m.start - from + skip..m.end - from + skip)
            .collect::<Vec<_>>();
        c.marked(
            &body,
            shown,
            &ink(14., soft),
            &marks,
            if l.picked && t.contrast {
                t.on_pick
            } else {
                t.text
            },
            0,
        );
    } else {
        let state = r.body.get().map(|b| b.state).filter(|s| !s.read());
        let s = match state {
            Some(s) => format!("{}   ·   {}", l.places.say(&f.path), say::short(s)),
            None => l.places.say(&f.path),
        };
        c.text(&s, low, &ink(14., soft));
    }
}
fn places_short(p: &Places, path: &Path) -> String {
    let s = p.say(path);
    s.rsplit(" › ").next().unwrap_or(&s).to_string()
}

pub struct Side<'a> {
    pub found: &'a Found,
    pub n: Option<usize>,
    pub ask: &'a Ask,
    pub places: &'a Places,
    pub theme: &'a Theme,
    pub peek: &'a Peek,
    /// 이 폴더의 글자도 읽기로 했는지.
    pub reads: bool,
    /// 지금 글자를 다 읽었는지.
    pub done: bool,
}
pub fn side(c: &Canvas, a: Area, s: &Side) {
    let t = s.theme;
    c.fill(a, 0., t.panel);
    let Some(h) = s.n.and_then(|n| s.found.hits.get(n)) else {
        return;
    };
    let (f, r) = s.found.row(h);
    let name = clean(&f.name(r));
    let (x, w) = (a.x + 18., a.w - 36.);
    if w < 60. {
        return;
    }
    // 아래쪽 정보부터 높이를 재고 남은 곳에 내용을 그린다.
    let mut facts: Vec<(String, f32, bool, u32)> = vec![];
    facts.push((name.clone(), 16., true, t.text));
    facts.push((s.places.say(&f.path), 14., false, t.soft));
    facts.push((
        if r.kind == Kind::Folder {
            say::moment(r.modified, now())
        } else {
            format!("{} · {}", say::size(r.size), say::moment(r.modified, now()))
        },
        14.,
        false,
        t.soft,
    ));
    if let Some(w) = disguise(&f.name(r)) {
        facts.push((w, 14., true, t.accent))
    }
    if r.flags & CLOUD != 0 {
        facts.push((
            "아직 PC에 내려받지 않은 파일이에요. 열면 내려받아요.".into(),
            14.,
            false,
            t.text,
        ))
    }
    let limit = a.h * 0.55;
    let mut sizes = vec![];
    for (i, (text, size, bold, _)) in facts.iter().enumerate() {
        let most = if i == 0 {
            size * 1.5 * 3.
        } else {
            size * 1.5 * 2.
        };
        sizes.push(height(text, *size, *bold, w).min(most))
    }
    let low = (sizes.iter().sum::<f32>() + 4. * sizes.len() as f32 + 24.).min(limit);
    let base = a.y + a.h - low;
    let top = area(x, a.y + 16., w, base - a.y - 28.);
    let here = s.peek.path == f.file(r);
    let mut drawn = false;
    if here && s.peek.picture.is_some() {
        drawn = c.picture(THUMB, top)
    }
    if here && !drawn && !s.peek.lines.is_empty() {
        drawn = true;
        let mut y = top.y;
        for (text, marks, head) in &s.peek.lines {
            let i = if *head {
                ink(14., t.accent).bold()
            } else {
                ink(15., t.text)
            }
            .mode(WRAP);
            let room = top.y + top.h - y;
            let need = height(text, i.size, i.bold, w);
            if room < i.size * 1.5 {
                break;
            }
            // 마지막 줄이 반쯤 잘려 보이지 않게 줄 단위로 끊는다.
            let fit = (room / (i.size * 1.5)).floor() * i.size * 1.5;
            c.marked(
                text,
                area(x, y, w, need.min(fit) + 1.),
                &i,
                marks,
                if t.contrast { t.accent } else { 0 },
                t.mark,
            );
            y += need + 5.
        }
    }
    if !drawn
        && r.kind == Kind::Folder
        && let Some(g) = s.found.list.get(&f.file(r))
        && !g.rows.is_empty()
    {
        drawn = true;
        c.text(
            &format!("안에 {}개", say::many(g.rows.len())),
            area(x, top.y, w, 20.),
            &ink(14., t.soft),
        );
        let fit = ((top.h - 26.) / 27.).max(0.) as usize;
        for (i, r) in g.rows.iter().take(fit).enumerate() {
            let y = top.y + 28. + 27. * i as f32;
            c.ring(x + 5., y + 11., 3.5, t.kind(r.kind), 0, 0.);
            let name = middle(&clean(&g.name(r)), 15., false, w - 20.);
            c.text(&name, area(x + 18., y, w - 18., 24.), &ink(15., t.text));
        }
    }
    if !drawn && top.h > 50. {
        let why = match (r.kind, r.body.get()) {
            (Kind::Folder, _) if s.found.list.get(&f.file(r)).is_some() => "빈 폴더예요.",
            (_, Some(b)) if !b.state.why().is_empty() && b.len == 0 => b.state.why(),
            _ if r.flags & CLOUD != 0 => "",
            (Kind::Document, None) if crate::docs::text::readable(&f.ext(r)) => {
                if !s.reads {
                    "이 폴더는 이름만 찾고 있어요."
                } else if s.done {
                    "다른 프로그램이 쓰는 중이라 글자를 못 읽었어요."
                } else {
                    "아직 글자를 읽지 않았어요. 차례가 되면 읽어요."
                }
            }
            (Kind::Document, None) => "이 종류는 이름으로만 찾아요.",
            _ => "",
        };
        let need = if why.is_empty() {
            0.
        } else {
            height(why, 15., false, w)
        };
        let y = top.y + (top.h - 40. - need).max(0.) / 2.;
        c.kind(r.kind, x + (w - 34.) / 2., y, t, None);
        if need > 0. {
            c.text(
                why,
                area(x, y + 46., w, need),
                &ink(15., t.soft).mode(WRAP | CENTER),
            );
        }
    }
    c.line(x, base - 2., x + w, base - 2., t.line, 1.);
    let mut y = base + 10.;
    for ((text, size, bold, paint), h) in facts.iter().zip(sizes) {
        if y + h > a.y + a.h {
            break;
        }
        let mut i = ink(*size, *paint).mode(WRAP);
        i.bold = *bold;
        let marks = if *bold && *size == 16. {
            marks_in(s.ask, text)
        } else {
            vec![]
        };
        c.marked(
            text,
            area(x, y, w, h + 1.),
            &i,
            &marks,
            if t.contrast { 0 } else { t.accent },
            0,
        );
        y += h + 4.
    }
}
