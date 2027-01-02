//! 찾기와 미리보기를 창과 따로 한다. 새 글자를 치면 앞의 일은 바로 버린다.
use crate::{docs::text::PLACE, engine::Shared, find::*, list::*, visual};
use std::{
    ops::Range,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering::*},
    },
    thread,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const FOUND: u32 = WM_APP + 22;
pub const PEEKED: u32 = WM_APP + 23;

struct Slot<T> {
    want: Mutex<Option<T>>,
    bell: Condvar,
    turn: AtomicU64,
}
impl<T> Slot<T> {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            want: Mutex::new(None),
            bell: Condvar::new(),
            turn: AtomicU64::new(0),
        })
    }
    fn put(&self, v: T) -> u64 {
        let n = self.turn.fetch_add(1, AcqRel) + 1;
        *self.want.lock().unwrap() = Some(v);
        self.bell.notify_one();
        n
    }
    fn take(&self) -> (T, u64) {
        let mut g = self.want.lock().unwrap();
        loop {
            if let Some(v) = g.take() {
                return (v, self.turn.load(Acquire));
            }
            g = self.bell.wait(g).unwrap()
        }
    }
}

pub struct Want {
    pub ask: Ask,
    pub opened: Opened,
    pub recent: bool,
    /// 같은 말로 다시 찾는 중. 중간 결과로 화면을 흔들지 않는다.
    pub again: bool,
}
pub struct Answer {
    pub turn: u64,
    pub ask: Arc<Ask>,
    pub found: Arc<Found>,
}
pub struct Seeker {
    slot: Arc<Slot<Want>>,
    out: Arc<Mutex<Option<Answer>>>,
}
impl Seeker {
    pub fn new(window: usize, s: Arc<Shared>) -> Self {
        let slot = Slot::<Want>::new();
        let out = Arc::new(Mutex::new(None));
        let (a, b) = (slot.clone(), out.clone());
        thread::spawn(move || {
            loop {
                let (w, turn) = a.take();
                let go = || a.turn.load(Relaxed) == turn;
                let ask = Arc::new(w.ask);
                let tell = |found: Found| {
                    if go() {
                        *b.lock().unwrap() = Some(Answer {
                            turn,
                            ask: ask.clone(),
                            found: Arc::new(found),
                        });
                        unsafe {
                            PostMessageW(window as _, FOUND, 0, 0);
                        }
                    }
                };
                let list = s.list();
                if ask.blank() {
                    tell(if w.recent {
                        recent(&list, &w.opened)
                    } else {
                        Found {
                            list,
                            whole: true,
                            ..Default::default()
                        }
                    });
                    continue;
                }
                let Some(first) = names(&list, &ask, &w.opened, &go) else {
                    continue;
                };
                if !ask.has_words() {
                    tell(first);
                    continue;
                }
                if !w.again {
                    tell(first.clone())
                }
                let mut last = None;
                bodies(&s, &first, &ask, &w.opened, &go, &mut |f| {
                    if w.again && !f.whole {
                        last = Some(f)
                    } else {
                        tell(f)
                    }
                });
            }
        });
        Self { slot, out }
    }
    pub fn ask(&self, w: Want) -> u64 {
        self.slot.put(w)
    }
    pub fn take(&self) -> Option<Answer> {
        self.out.lock().unwrap().take()
    }
}

#[derive(Default, Clone)]
pub struct Peek {
    pub path: PathBuf,
    /// 글 한 줄, 굵게 할 곳, 슬라이드 번호처럼 자리를 알리는 줄인지.
    pub lines: Vec<(String, Vec<Range<usize>>, bool)>,
    pub picture: Option<Arc<(Vec<u32>, usize, usize)>>,
}
pub struct Look {
    pub path: PathBuf,
    pub body: Option<Arc<Body>>,
    pub picture: bool,
    pub ask: Arc<Ask>,
}
pub struct Peeker {
    slot: Arc<Slot<Look>>,
    out: Arc<Mutex<Option<Peek>>>,
}
impl Peeker {
    pub fn new(window: usize, s: Arc<Shared>) -> Self {
        let slot = Slot::<Look>::new();
        let out = Arc::new(Mutex::new(None));
        let (a, b) = (slot.clone(), out.clone());
        thread::spawn(move || {
            loop {
                let (w, turn) = a.take();
                let mut p = Peek {
                    path: w.path.clone(),
                    ..Default::default()
                };
                if let Some(text) = w.body.as_ref().and_then(|b| s.text(b)) {
                    p.lines = excerpt(&text, &w.ask)
                }
                if w.picture {
                    // 화살표로 빠르게 지나가는 동안에는 그림을 열지 않는다.
                    thread::sleep(std::time::Duration::from_millis(60));
                    if a.turn.load(Relaxed) != turn {
                        continue;
                    }
                    p.picture = visual::small(&w.path).map(|f| Arc::new((f.p, f.w, f.h)))
                }
                if a.turn.load(Relaxed) == turn {
                    *b.lock().unwrap() = Some(p);
                    unsafe {
                        PostMessageW(window as _, PEEKED, 0, 0);
                    }
                }
            }
        });
        Self { slot, out }
    }
    pub fn ask(&self, l: Look) {
        self.slot.put(l);
    }
    pub fn take(&self) -> Option<Peek> {
        self.out.lock().unwrap().take()
    }
}

fn excerpt(text: &str, ask: &Ask) -> Vec<(String, Vec<Range<usize>>, bool)> {
    let lines = text.lines().collect::<Vec<_>>();
    let hit = ask
        .has_words()
        .then(|| {
            // 낱말이 가장 많이 모인 줄부터 보여 준다.
            let mut best = (0, 0);
            for (i, l) in lines.iter().enumerate().take(20_000) {
                if !l.starts_with(PLACE) {
                    let n = marks_in(ask, l).len();
                    if n > best.0 {
                        best = (n, i)
                    }
                }
            }
            (best.0 > 0).then_some(best.1)
        })
        .flatten();
    let mut from = hit.unwrap_or(0).saturating_sub(1);
    if let Some(h) = hit {
        // 몇 번째 슬라이드인지 함께 보인다.
        if let Some(p) = (0..=h).rev().find(|&i| lines[i].starts_with(PLACE))
            && h - p < 4
        {
            from = p
        }
    }
    let (mut out, mut total) = (vec![], 0);
    if let Some(h) = hit
        && let Some(p) = (0..from).rev().find(|&i| lines[i].starts_with(PLACE))
        && p < h
        && !lines[from].starts_with(PLACE)
    {
        out.push((lines[p][PLACE.len_utf8()..].to_string(), vec![], true))
    }
    for (i, l) in lines.iter().enumerate().skip(from) {
        if let Some(p) = l.strip_prefix(PLACE) {
            out.push((super::clean(p), vec![], true));
            continue;
        }
        let mut s = super::clean(l);
        let mut marks = marks_in(ask, &s);
        if s.chars().count() > 260 {
            // 아주 긴 줄은 맞은 곳 앞뒤만 보여 준다.
            let units = s.encode_utf16().collect::<Vec<_>>();
            let at = marks.first().map_or(0, |m| m.start.saturating_sub(60));
            s = String::from_utf16_lossy(&units[at..(at + 260).min(units.len())]) + " …";
            marks = marks_in(ask, &s)
        }
        total += s.len();
        out.push((s, if Some(i) >= hit { marks } else { vec![] }, false));
        if total > 2400 || out.len() > 60 {
            break;
        }
    }
    out
}

#[cfg(test)]
#[test]
fn excerpt_starts_where_the_words_are() {
    let mut text = String::from("\u{2}슬라이드 1\n첫 장\n\u{2}슬라이드 2\n소개\n");
    text += &"빈 이야기\n".repeat(30);
    text += "\u{2}슬라이드 9\n이미지는 층으로 쌓인다\n도커를 켠다\n끝";
    let e = excerpt(&text, &Ask::new("도커"));
    assert_eq!(e[0].0, "슬라이드 9");
    assert!(e[0].2 && e.iter().any(|l| l.0.starts_with("도커") && !l.1.is_empty()));
    assert_eq!(excerpt(&text, &Ask::new(""))[1].0, "첫 장");
}
