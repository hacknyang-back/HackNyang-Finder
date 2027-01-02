//! 정리 탭. 미리 본 것만 옮기고, 끝나면 되돌리기를 먼저 보인다.
use super::{paint::*, rows::ROW, *};
use crate::{
    scan::Control,
    tidy::*,
    vault::{Job, Move, Plan, Step, Why, Work, past},
};
use std::{
    collections::BTreeMap,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread::JoinHandle,
};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize};

pub const NEAT: u32 = WM_APP + 28;
pub const TITLES: [&str; 4] = [
    "똑같은 파일 치우기",
    "종류별로 나누기",
    "오래된 설치 파일",
    "큰 파일 보기",
];

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Desk {
    #[default]
    Cards,
    Look(u8),
    Work,
    Done,
    Past,
    Stuck,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Tidy,
    Undo,
    Empty,
}
#[derive(Clone)]
pub struct Last {
    what: What,
    card: u8,
    stamp: u64,
    good: usize,
    left: BTreeMap<Why, usize>,
    broken: bool,
    off: bool,
}
#[derive(Clone, Default)]
pub struct Board {
    pub dir: PathBuf,
    survey: Option<Arc<Survey>>,
    gone: bool,
    drafts: [Option<Arc<Draft>>; 3],
    big: Arc<Vec<Thing>>,
    read: (usize, usize),
    busy: Option<(What, usize, usize)>,
    last: Option<Last>,
    past: Arc<Vec<Job>>,
    bad: usize,
    ready: bool,
}
enum Order {
    Look(PathBuf),
    Run(Plan),
    Resume(u64),
    Undo(u64),
    Empty(u64),
}
pub struct Neat {
    board: Arc<Mutex<Board>>,
    tx: Mutex<Option<Sender<Order>>>,
    look: Arc<Mutex<Control>>,
    work: Arc<Mutex<Control>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}
struct Hand {
    window: usize,
    store: PathBuf,
    s: Arc<Shared>,
    board: Arc<Mutex<Board>>,
    look: Arc<Mutex<Control>>,
    work: Arc<Mutex<Control>>,
}
impl Hand {
    fn tell(&self, f: impl FnOnce(&mut Board)) {
        f(&mut self.board.lock().unwrap());
        unsafe {
            PostMessageW(self.window as _, NEAT, 0, 0);
        }
    }
    fn past(&self) {
        let (jobs, bad) = past(&self.store, self.s.seal());
        self.tell(|b| {
            b.past = Arc::new(jobs);
            b.bad = bad;
            b.ready = true
        })
    }
    fn look(&self, dir: PathBuf) {
        let c = self.look.lock().unwrap().clone();
        self.tell(|b| {
            if b.dir != dir {
                b.survey = None
            }
            b.dir = dir.clone();
            b.gone = false;
            b.drafts = Default::default();
            b.read = (0, 0)
        });
        let Ok(sv) = survey(&dir, &|| c.tick(0)) else {
            return self.tell(|b| b.gone = true);
        };
        if !c.tick(0) {
            return;
        }
        let sv = Arc::new(sv);
        let at = now();
        self.tell(|b| {
            b.survey = Some(sv.clone());
            b.big = Arc::new(big(&sv))
        });
        for (n, f) in [(1, kinds as fn(&_, _, &_) -> _), (2, setups)] {
            let Some(d) = f(&sv, at, &c) else { return };
            self.tell(|b| b.drafts[n] = Some(Arc::new(d)))
        }
        let list = self.s.list();
        let mut when = Instant::now();
        let d = same(&sv, &list, at, &c, &mut |n, all| {
            if when.elapsed().as_millis() > 100 {
                when = Instant::now();
                self.tell(|b| b.read = (n, all))
            }
        });
        if let Some(d) = d {
            self.tell(|b| b.drafts[0] = Some(Arc::new(d)))
        }
    }
    fn work(&self, what: What, job: std::io::Result<Work>) {
        let c = self.work.lock().unwrap().clone();
        let mut when = Instant::now();
        let mut tell = |n: usize, all: usize| {
            if when.elapsed().as_millis() > 40 {
                when = Instant::now();
                self.tell(|b| b.busy = Some((what, n, all)))
            }
        };
        let mut last = Last {
            what,
            card: 0,
            stamp: 0,
            good: 0,
            left: BTreeMap::new(),
            broken: true,
            off: matches!(&job, Err(e) if e.kind() == std::io::ErrorKind::NotConnected),
        };
        if let Ok(mut w) = job {
            let all = w.job.steps.len();
            last.card = w.job.plan.card;
            last.stamp = w.job.stamp;
            self.tell(|b| b.busy = Some((what, 0, all)));
            let count = |v: &mut BTreeMap<Why, usize>, w| *v.entry(w).or_default() += 1;
            let result = match what {
                What::Tidy => w.run(&c, &mut tell).map(|_| {
                    last.good = w.job.moved();
                    for s in &w.job.steps {
                        if let Step::Skip(y) = s {
                            count(&mut last.left, *y)
                        }
                    }
                }),
                What::Undo => w.undo(&c, &mut tell).map(|_| {
                    last.good = w.job.count(|s| s == Step::Back);
                    for y in w.job.stays.values() {
                        count(&mut last.left, *y)
                    }
                }),
                What::Empty => w.empty(&c, &mut tell).map(|left| {
                    last.good = w.job.count(|s| s == Step::Binned);
                    last.left = left
                }),
            };
            last.broken = result.is_err();
            if what == What::Tidy {
                w.drop_if_nothing()
            }
        }
        self.tell(|b| {
            b.busy = None;
            b.last = Some(last)
        });
        self.past()
    }
    fn run(self, rx: Receiver<Order>) {
        // 휴지통은 COM을 쓴다. 정리 일은 모두 이 스레드 하나에서 차례로 한다.
        unsafe {
            CoInitializeEx(null(), 2);
        }
        self.past();
        while let Ok(o) = rx.recv() {
            let seal = self.s.seal();
            match o {
                Order::Look(d) => self.look(d),
                Order::Run(p) => self.work(What::Tidy, Work::new(&self.store, seal, p)),
                Order::Resume(n) => self.work(What::Tidy, Work::again(&self.store, seal, n)),
                Order::Undo(n) => self.work(What::Undo, Work::again(&self.store, seal, n)),
                Order::Empty(n) => self.work(What::Empty, Work::again(&self.store, seal, n)),
            }
        }
        unsafe { CoUninitialize() }
    }
}
impl Neat {
    pub fn new(window: usize, dir: &Path, s: Arc<Shared>) -> Self {
        let (tx, rx) = channel();
        let board = Arc::new(Mutex::new(Board::default()));
        let (look, work) = (
            Arc::new(Mutex::new(Control::default())),
            Arc::new(Mutex::new(Control::default())),
        );
        let hand = Hand {
            window,
            store: dir.join("tidy"),
            s,
            board: board.clone(),
            look: look.clone(),
            work: work.clone(),
        };
        Self {
            board,
            tx: Mutex::new(Some(tx)),
            look,
            work,
            thread: Mutex::new(Some(std::thread::spawn(move || hand.run(rx)))),
        }
    }
    fn send(&self, o: Order) {
        // 세던 일은 그만두고 새 일을 먼저 한다.
        self.rest();
        if !matches!(o, Order::Look(_)) {
            *self.work.lock().unwrap() = Control::default()
        }
        if let Some(tx) = &*self.tx.lock().unwrap() {
            let _ = tx.send(o);
        }
    }
    /// 세던 것을 그만둔다.
    pub fn rest(&self) {
        let mut c = self.look.lock().unwrap();
        c.cancel();
        *c = Control::default()
    }
    fn halt(&self) {
        self.work.lock().unwrap().cancel()
    }
    /// 옮기던 것은 기록까지 마치고 끝낸다.
    pub fn stop(&self) {
        self.halt();
        self.rest();
        self.tx.lock().unwrap().take();
        if let Some(t) = self.thread.lock().unwrap().take() {
            let _ = t.join();
        }
    }
}

/// 화면 하나에 필요한 것.
#[derive(Default)]
pub struct Table {
    pub desk: Desk,
    pub board: Board,
    draft: Option<Arc<Draft>>,
    picks: Vec<bool>,
    told: bool,
}
impl Table {
    fn chosen(&self) -> usize {
        self.picks.iter().filter(|p| **p).count()
    }
    pub fn rows(&self) -> usize {
        match self.desk {
            Desk::Look(3) => self.board.big.len(),
            Desk::Look(_) => self.picks.len(),
            Desk::Past => self.board.past.len(),
            _ => 0,
        }
    }
    fn stuck(&self) -> Option<&Job> {
        self.board.past.iter().find(|j| j.stuck())
    }
}
fn reasons(left: &BTreeMap<Why, usize>) -> String {
    let mut v = left.iter().collect::<Vec<_>>();
    v.sort_by_key(|x| std::cmp::Reverse(*x.1));
    let more = v.len().saturating_sub(3);
    let mut s = v
        .iter()
        .take(3)
        .map(|(w, n)| format!("{} {}개", w.text(), say::many(**n)))
        .collect::<Vec<_>>()
        .join(" · ");
    if more > 0 {
        s += &format!(" · 그 밖의 이유 {more}가지")
    }
    s
}
fn verb(card: u8) -> &'static str {
    if card == 1 {
        "나눴어요"
    } else {
        "치웠어요"
    }
}

impl App {
    fn place(&self, p: &Path) -> String {
        self.places.say(p)
    }
    fn dir_name(&self, p: &Path) -> String {
        let s = self.place(p);
        s.rsplit(" › ").next().unwrap_or(&s).to_string()
    }
    /// 처음 정리를 열 때 살펴볼 곳. 찾기에서 고르지 않은 폴더는 먼저 묻는다.
    fn tidy_dir(&self) -> Option<PathBuf> {
        if let Some(d) = self.set.borrow().tidy.clone() {
            return Some(d);
        }
        let d = self.places.0.iter().find(|p| p.0 == "다운로드")?.1.clone();
        let d = allow(&d).ok()?;
        self.shared()
            .roots()
            .iter()
            .any(|r| d.starts_with(&r.path))
            .then_some(d)
    }
    pub fn open_neat(&self) {
        let desk = self.table.borrow().desk;
        if desk != Desk::Work && self.table.borrow().stuck().is_some() {
            self.table.borrow_mut().desk = Desk::Stuck
        } else if desk == Desk::Cards || desk == Desk::Stuck {
            self.table.borrow_mut().desk = Desk::Cards;
            self.survey()
        }
        self.window(Page::Neat)
    }
    fn survey(&self) {
        if let Some(d) = self.tidy_dir() {
            self.neat.send(Order::Look(d))
        }
    }
    fn desk(&self, d: Desk) {
        self.table.borrow_mut().desk = d;
        // 앞 화면에서 한 말은 여기서 맞지 않는다.
        self.note.borrow_mut().take();
        self.fill_neat();
        self.arrange();
        unsafe {
            InvalidateRect(self.h, null(), 0);
        }
        self.focus()
    }
    pub fn neat_focus(&self) -> i32 {
        match self.table.borrow().desk {
            Desk::Cards if self.table.borrow().board.dir.as_os_str().is_empty() => id::N_DOWN,
            Desk::Cards => id::N_CARDS[0],
            Desk::Look(_) | Desk::Past => id::N_LIST,
            Desk::Work => id::N_STOP,
            Desk::Done => id::N_OK,
            Desk::Stuck => id::N_RESUME,
        }
    }
    /// 정리하는 쪽에서 새 소식이 왔다.
    pub fn neat_news(&self) {
        let new = self.neat.board.lock().unwrap().clone();
        let (was, desk, first) = {
            let mut t = self.table.borrow_mut();
            let was = t.board.busy.is_some();
            let first = !t.board.ready && new.ready;
            t.board = new;
            (was, t.desk, first)
        };
        let busy = self.table.borrow().board.busy.is_some();
        if desk == Desk::Work && !busy && self.table.borrow().board.last.is_some() {
            if self.page.get() != Page::Neat {
                // 다른 화면에서 글을 치는 중일 수 있다. 알리기만 한다.
                self.table.borrow_mut().desk = Desk::Done;
                self.say("정리 일이 끝났어요. 결과는 정리 탭에 있어요.");
                return;
            }
            // 결과를 먼저 보인 다음 남은 것을 다시 센다.
            self.desk(Desk::Done);
            return;
        }
        if first && self.table.borrow().stuck().is_some() && self.set.borrow().ready {
            self.table.borrow_mut().desk = Desk::Stuck;
            if unsafe { IsWindowVisible(self.h) != 0 } {
                self.table.borrow_mut().told = true;
                self.window(Page::Neat)
            }
            return;
        }
        if self.page.get() == Page::Neat {
            self.fill_neat();
            if was != busy || matches!(desk, Desk::Cards | Desk::Past) {
                self.arrange()
            }
            if desk == Desk::Work {
                unsafe {
                    InvalidateRect(self.h, null(), 0);
                }
            }
        }
    }
    /// 방금 끝낸 정리에서는 되돌리기가 가장 눈에 띈다.
    pub fn undo_first(&self) -> bool {
        self.table.borrow().desk == Desk::Done
    }
    pub fn neat_stuck(&self) -> bool {
        let mut t = self.table.borrow_mut();
        let yes = !t.told && t.stuck().is_some();
        t.told |= yes;
        yes
    }

    /// 지금 화면의 글을 모두 채운다.
    pub fn fill_neat(&self) {
        let t = self.table.borrow();
        let b = &t.board;
        unsafe {
            let l = self.ctl(id::N_LIST);
            if SendMessageW(l, LVM_GETITEMCOUNT, 0, 0) as usize != t.rows() {
                SendMessageW(
                    l,
                    LVM_SETITEMCOUNT,
                    t.rows(),
                    (LVSICF_NOSCROLL | LVSICF_NOINVALIDATEALL) as _,
                );
            }
            InvalidateRect(l, null(), 0);
        }
        let (mut head, mut line, mut title, mut lead) =
            (String::new(), String::new(), String::new(), String::new());
        match t.desk {
            Desk::Cards if b.dir.as_os_str().is_empty() => {
                head = "어느 폴더를 정리할까요?".into();
                line = "고르기 전에는 살펴보지 않아요. 살펴보기만 해서는 아무것도 옮기지 않아요."
                    .into()
            }
            Desk::Cards => {
                head = format!("{} 정리", self.dir_name(&b.dir));
                line = match &b.survey {
                    _ if b.gone => "폴더를 열 수 없어요. 다른 폴더를 골라 주세요.".into(),
                    None => "파일을 세는 중이에요.".into(),
                    Some(s) => {
                        let mut l = format!(
                            "{}에 파일 {}개 · {}",
                            self.place(&b.dir),
                            say::many(s.things.len()),
                            say::size(s.bytes)
                        );
                        if s.shut > 0 {
                            l += &format!(
                                "\n프로그램이나 만드는 중인 자료가 든 폴더 {}개는 건드리지 않아요.",
                                say::many(s.shut)
                            )
                        }
                        if s.denied > 0 {
                            l += &format!(
                                "{}읽지 못한 폴더 {}개는 뺐어요.",
                                if s.shut > 0 { " " } else { "\n" },
                                say::many(s.denied)
                            )
                        }
                        l
                    }
                };
                for (n, c) in id::N_CARDS.iter().enumerate() {
                    let text = if b.gone {
                        "-".into()
                    } else if n == 3 {
                        match (&b.survey, b.big.len()) {
                            (None, _) => "세는 중".into(),
                            (_, 0) => "1 GB 넘는 것이 없어요".into(),
                            (_, n) => format!("1 GB 넘는 것 {}개", say::many(n)),
                        }
                    } else {
                        match &b.drafts[n] {
                            None if n == 0 && b.read.1 > 0 => {
                                format!(
                                    "세는 중 · {} / {}",
                                    say::many(b.read.0),
                                    say::many(b.read.1)
                                )
                            }
                            None => "세는 중".into(),
                            // 없는 것과 못 옮기는 것은 다르다.
                            Some(d) if d.plan.moves.is_empty() && !d.left.is_empty() => format!(
                                "옮길 수 있는 것이 없어요 · 뺀 파일 {}개",
                                say::many(d.left.values().sum::<usize>())
                            ),
                            Some(d) if d.plan.moves.is_empty() => [
                                "똑같은 파일이 없어요",
                                "나눌 파일이 없어요",
                                "오래된 것이 없어요",
                            ][n]
                                .into(),
                            Some(d) => format!(
                                "{}개 · {}",
                                say::many(d.plan.moves.len()),
                                say::size(d.bytes())
                            ),
                        }
                    };
                    self.set(*c, &format!("{}\n{text}", TITLES[n]))
                }
            }
            Desk::Look(3) => {
                head = TITLES[3].into();
                line = "보기만 해요. Enter를 누르면 폴더에서 볼 수 있어요.".into()
            }
            Desk::Look(n) => {
                head = TITLES[n as usize].into();
                let d = t.draft.as_ref();
                line = [
                    "내용이 처음부터 끝까지 똑같은 것만 모았어요. 하나는 꼭 남겨요.",
                    "이 폴더 바로 아래에 있는 파일만 옮겨요. 이름은 그대로예요.",
                    "90일 넘게 그대로인 설치 파일이에요. 치울 것을 골라 주세요.",
                ][n as usize]
                    .into();
                if let Some(d) = d
                    && !d.left.is_empty()
                {
                    line += &format!("\n뺀 파일: {}", reasons(&d.left))
                }
                let c = t.chosen();
                let sum = d.map_or(0, |d| {
                    d.plan
                        .moves
                        .iter()
                        .zip(&t.picks)
                        .filter(|x| *x.1)
                        .map(|x| x.0.mark.size)
                        .sum()
                });
                self.set(
                    id::N_WILL,
                    &if c == 0 {
                        "옮길 파일을 골라 주세요.".to_string()
                    } else if n == 1 {
                        format!(
                            "{}개를 종류별 폴더로 옮겨요. 되돌릴 수 있어요.",
                            say::many(c)
                        )
                    } else {
                        format!(
                            "{}개({})를 보관함으로 옮겨요. 되돌릴 수 있어요.",
                            say::many(c),
                            say::size(sum)
                        )
                    },
                );
                self.set(id::N_GO, if n == 1 { "나누기" } else { "치우기" });
                self.set(
                    id::N_ALL,
                    if c == t.picks.len() {
                        "모두 빼기"
                    } else {
                        "모두 고르기"
                    },
                )
            }
            Desk::Work => {
                let (what, n, all) = b.busy.unwrap_or((What::Tidy, 0, 0));
                title = match what {
                    What::Tidy => "옮기는 중이에요",
                    What::Undo => "되돌리는 중이에요",
                    What::Empty => "휴지통으로 보내는 중이에요",
                }
                .into();
                lead = if all == 0 {
                    "기록을 먼저 쓰고 있어요.".into()
                } else {
                    format!("{}개 중 {}개", say::many(all), say::many(n))
                };
                lead += "\n창을 닫거나 꺼져도 지금까지 한 일은 기억해요."
            }
            Desk::Done => {
                if let Some(l) = &b.last {
                    let n = say::many(l.good);
                    title = match l.what {
                        _ if l.off => "정리한 드라이브를 찾지 못했어요".into(),
                        _ if l.broken => "끝까지 하지 못했어요".into(),
                        What::Tidy if l.good == 0 => "옮긴 파일이 없어요".into(),
                        What::Tidy => format!("{n}개를 {}", verb(l.card)),
                        What::Undo => format!("{n}개를 제자리로 되돌렸어요"),
                        What::Empty if l.good == 0 => "휴지통으로 보낸 파일이 없어요".into(),
                        What::Empty => format!("{n}개를 휴지통으로 보냈어요"),
                    };
                    lead = if l.off {
                        "옮긴 파일이 있는 드라이브를 연결한 뒤 다시 해 주세요. 아무것도 바꾸지 않았고 기록도 그대로예요.".into()
                    } else if l.broken {
                        "정리 기록을 쓰지 못해서 멈췄어요. 디스크 공간을 확인해 주세요. 옮긴 것은 지난 정리에서 되돌릴 수 있어요.".into()
                    } else if !l.left.is_empty() {
                        let n = l.left.values().sum::<usize>();
                        format!("그대로 둔 파일 {}개: {}", say::many(n), reasons(&l.left))
                    } else if l.what == What::Empty {
                        "되찾으려면 Windows 휴지통에서 복원하세요. 휴지통을 비워야 공간이 생겨요."
                            .into()
                    } else if l.what == What::Tidy && l.card != 1 {
                        "디스크 공간은 아직 그대로예요. 공간을 비우려면 보관함을 비워 주세요."
                            .into()
                    } else {
                        String::new()
                    };
                    self.set(
                        id::N_PAST,
                        if l.what == What::Tidy && l.card != 1 {
                            "보관함 보기"
                        } else {
                            "지난 정리 보기"
                        },
                    )
                }
            }
            Desk::Past => {
                head = "지난 정리와 보관함".into();
                let sum = b.past.iter().filter(|j| !j.off && j.plan.room.is_some());
                let (n, size) = sum.fold((0, 0), |a, j| (a.0 + j.moved(), a.1 + j.bytes()));
                line = if n > 0 {
                    format!(
                        "보관함에 {}개 · {}가 있어요. 공간을 비우려면 보관함을 비워 주세요.\n비운 파일은 Windows 휴지통으로 가요.",
                        say::many(n),
                        say::size(size)
                    )
                } else {
                    "보관함은 비어 있어요.".into()
                };
                if b.bad > 0 {
                    line += &format!(
                        "\n읽지 못한 정리 기록이 {}개 있어요. 옮긴 파일은 보관함이나 종류별 폴더에 그대로 있어요.",
                        b.bad
                    )
                }
                if b.past.is_empty() && b.bad == 0 {
                    line = "아직 정리한 적이 없어요.".into()
                }
                let j = self.picked_row().and_then(|i| b.past.get(i));
                let on = |id, yes: bool| unsafe {
                    EnableWindow(self.ctl(id), yes as _);
                };
                on(id::N_UNDO, j.is_some_and(|j| j.moved() > 0));
                on(
                    id::N_EMPTY,
                    j.is_some_and(|j| j.moved() > 0 && j.plan.room.is_some()),
                );
                on(id::N_OPEN, n > 0 || b.bad > 0)
            }
            Desk::Stuck => {
                if let Some(j) = t.stuck() {
                    let all = say::many(j.steps.len());
                    title = "지난번에 하던 정리가 있어요".into();
                    lead = if j.backward() {
                        format!(
                            "{all}개 중 {}개를 되돌리다가 멈췄어요.",
                            say::many(j.count(|s| s == Step::Back))
                        )
                    } else {
                        format!("{all}개 중 {}개까지 했어요.", say::many(j.moved()))
                    };
                    lead += &format!("\n{}", self.place(&j.plan.dir));
                    self.set(
                        id::N_RESUME,
                        if j.backward() {
                            "이어서 되돌리기"
                        } else {
                            "이어서"
                        },
                    )
                }
            }
        }
        if t.desk == Desk::Cards {
            let n = b.past.iter().filter(|j| !j.off && j.plan.room.is_some());
            let (n, size) = n.fold((0, 0), |a, j| (a.0 + j.moved(), a.1 + j.bytes()));
            self.set(
                id::N_PAST,
                &if n > 0 {
                    format!("지난 정리와 보관함 · {}", say::size(size))
                } else {
                    "지난 정리와 보관함".into()
                },
            )
        }
        if t.desk != Desk::Past {
            unsafe {
                EnableWindow(self.ctl(id::N_UNDO), 1);
            }
        }
        for (id, s) in [
            (id::N_HEAD, head),
            (id::N_LINE, line),
            (id::TITLE, title),
            (id::LEAD, lead),
        ] {
            if !s.is_empty() || matches!(id, id::LEAD) {
                self.set(id, &s)
            }
        }
    }

    pub fn arrange_neat(&self, p: &view::Plan, w: f32, y: f32, h: f32) {
        let t = self.table.borrow();
        let low = h - view::FOOT;
        let wide = w - 64.;
        let row = |ids: &[(i32, f32)], y: f32, mid: bool| {
            let all = ids.iter().map(|i| i.1 + 10.).sum::<f32>() - 10.;
            let mut x = if mid { (w - all) / 2. } else { 32. };
            for (id, bw) in ids {
                p.put(*id, area(x, y, *bw, 42.));
                x += bw + 10.
            }
        };
        match t.desk {
            Desk::Cards => {
                p.put(id::N_HEAD, area(32., y + 22., wide - 130., 38.));
                p.put(id::N_LINE, area(32., y + 64., wide, 46.));
                if t.board.dir.as_os_str().is_empty() {
                    row(&[(id::N_DOWN, 190.), (id::N_DIR, 130.)], y + 122., false)
                } else {
                    p.put(id::N_DIR, area(w - 32. - 118., y + 22., 118., 36.));
                    let cw = (wide - 16.) / 2.;
                    let ch = ((low - y - 122. - 62. - 16.) / 2.).clamp(76., 116.);
                    for (n, c) in id::N_CARDS.iter().enumerate() {
                        let (i, j) = ((n % 2) as f32, (n / 2) as f32);
                        p.put(
                            *c,
                            area(32. + i * (cw + 16.), y + 118. + j * (ch + 16.), cw, ch),
                        )
                    }
                    p.put(
                        id::N_PAST,
                        area(32., y + 118. + 2. * (ch + 16.) + 4., 270., 40.),
                    )
                }
            }
            Desk::Look(n) => {
                p.put(id::N_HEAD, area(32., y + 14., wide, 38.));
                p.put(id::N_LINE, area(32., y + 54., wide, 44.));
                let end = low - 62.;
                p.put(id::N_LIST, area(24., y + 104., w - 48., end - y - 104.));
                if n == 3 {
                    row(&[(id::N_BACK, 84.)], end + 12., false)
                } else {
                    row(&[(id::N_BACK, 84.), (id::N_ALL, 116.)], end + 12., false);
                    p.put(id::N_GO, area(w - 32. - 120., end + 12., 120., 42.));
                    p.put(id::N_WILL, area(260., end + 22., w - 260. - 168., 24.))
                }
            }
            Desk::Past => {
                p.put(id::N_HEAD, area(32., y + 14., wide, 38.));
                p.put(id::N_LINE, area(32., y + 54., wide, 64.));
                let end = low - 62.;
                if t.rows() > 0 {
                    p.put(id::N_LIST, area(24., y + 122., w - 48., end - y - 122.))
                }
                row(
                    &[
                        (id::N_BACK, 84.),
                        (id::N_UNDO, 116.),
                        (id::N_EMPTY, 150.),
                        (id::N_OPEN, 170.),
                    ],
                    end + 12.,
                    false,
                )
            }
            Desk::Work | Desk::Stuck => {
                let at = y + (low - y - 230.) / 2.;
                p.put(id::TITLE, area(32., at, wide, 40.));
                p.put(id::LEAD, area(32., at + 54., wide, 56.));
                if t.desk == Desk::Work {
                    row(&[(id::N_STOP, 130.)], at + 170., true)
                } else {
                    row(
                        &[(id::N_RESUME, 170.), (id::N_UNDO, 116.), (id::N_BACK, 84.)],
                        at + 150.,
                        true,
                    )
                }
            }
            Desk::Done => {
                let a = self.neat_cat(w, y, h);
                let at = a.y + a.h + 14.;
                p.put(id::TITLE, area(32., at, wide, 40.));
                p.put(id::LEAD, area(56., at + 46., w - 112., 66.));
                let l = t.board.last.as_ref();
                let undo = l.is_some_and(|l| l.what == What::Tidy && l.good > 0);
                if undo {
                    row(
                        &[(id::N_UNDO, 130.), (id::N_PAST, 150.), (id::N_OK, 100.)],
                        at + 122.,
                        true,
                    )
                } else {
                    row(&[(id::N_PAST, 150.), (id::N_OK, 100.)], at + 122., true)
                }
            }
        }
    }
    fn neat_cat(&self, w: f32, y: f32, h: f32) -> Area {
        let room = h - view::FOOT - y;
        let c = (room - 200.).clamp(60., 210.);
        area(0., y + (room - c - 180.) / 2., w, c)
    }
    pub fn draw_neat(&self, c: &Canvas, w: f32, y: f32, h: f32) {
        let t = self.theme.get();
        let tb = self.table.borrow();
        c.line(0., y - 0.5, w, y - 0.5, t.line, 1.);
        match tb.desk {
            Desk::Done => {
                paint::load_cat();
                c.picture(CAT, self.neat_cat(w, y, h));
            }
            Desk::Work => {
                let (_, n, all) = tb.board.busy.unwrap_or((What::Tidy, 0, 1));
                let at = y + (h - view::FOOT - y - 230.) / 2. + 130.;
                let a = area((w - 420.) / 2., at, 420., 8.);
                c.fill(a, 4., t.hover);
                c.fill(
                    Area {
                        w: (a.w * n as f32 / all.max(1) as f32).max(8.),
                        ..a
                    },
                    4.,
                    t.accent,
                )
            }
            _ => (),
        }
    }

    pub fn picked_row(&self) -> Option<usize> {
        let n = unsafe {
            SendMessageW(
                self.ctl(id::N_LIST),
                LVM_GETNEXTITEM,
                usize::MAX,
                LVNI_SELECTED as _,
            )
        };
        (n >= 0).then_some(n as usize)
    }
    fn past_words(&self, j: &Job) -> (String, String) {
        let a = format!(
            "{} · {} · {}",
            say::moment(j.plan.at, now()),
            ["똑같은 파일", "종류별로 나누기", "설치 파일"][j.plan.card as usize % 3],
            self.place(&j.plan.dir)
        );
        let (moved, back, bin) = (
            j.moved(),
            j.count(|s| s == Step::Back),
            j.count(|s| s == Step::Binned),
        );
        let mut v = vec![];
        if moved > 0 {
            v.push(if j.plan.room.is_some() {
                format!("보관함에 {}개 · {}", say::many(moved), say::size(j.bytes()))
            } else {
                format!("{}개를 나눴어요", say::many(moved))
            })
        }
        if back > 0 {
            v.push(format!("{}개를 되돌렸어요", say::many(back)))
        }
        if bin > 0 {
            v.push(format!("{}개를 휴지통으로 보냈어요", say::many(bin)))
        }
        let away = j.count(|s| s == Step::Away);
        if away > 0 {
            v.push(format!("그 뒤 직접 옮기거나 지운 것 {}개", say::many(away)))
        }
        if j.off {
            v.push("드라이브가 연결되어 있지 않아요".into())
        }
        if let Some(w) = j.stays.values().next() {
            v.push(format!(
                "되돌리지 못한 것 {}개({})",
                say::many(j.stays.len()),
                w.text()
            ))
        }
        if v.is_empty() {
            v.push("옮긴 파일이 없어요".into())
        }
        (a, v.join(" · "))
    }
    /// 화면 읽기 프로그램이 읽는 한 줄.
    pub fn neat_spoken(&self, n: usize) -> String {
        let t = self.table.borrow();
        let name = |p: &Path| clean(&p.file_name().unwrap_or_default().to_string_lossy());
        match t.desk {
            Desk::Look(3) => t.board.big.get(n).map_or(String::new(), |b| {
                format!(
                    "{}, {}, {}",
                    name(&b.path),
                    say::size(b.size),
                    self.place(b.path.parent().unwrap_or(&b.path))
                )
            }),
            Desk::Look(card) => match t.draft.as_ref().and_then(|d| d.plan.moves.get(n)) {
                Some(m) => format!(
                    "{}, {}, {}, {}",
                    if t.picks[n] { "고름" } else { "뺌" },
                    name(&m.from),
                    say::size(m.mark.size),
                    self.move_words(card, m)
                ),
                None => String::new(),
            },
            Desk::Past => t.board.past.get(n).map_or(String::new(), |j| {
                let (a, b) = self.past_words(j);
                format!("{a}, {b}")
            }),
            _ => String::new(),
        }
    }
    /// 무엇이 어디로 가고 무엇이 왜 남는지.
    fn move_words(&self, card: u8, m: &Move) -> String {
        let from = self.place(m.from.parent().unwrap_or(&m.from));
        match &m.keep {
            Some((k, _)) => format!(
                "{from} → 보관함 · 남는 것: {} ({}, {})",
                clean(&k.file_name().unwrap_or_default().to_string_lossy()),
                self.place(k.parent().unwrap_or(k)),
                m.note
            ),
            None if card == 1 => format!("{from} → {from} › {}", m.note),
            None => format!("{from} → 보관함 · {}", m.note),
        }
    }
    pub fn neat_row(&self, c: &Canvas, n: usize, w: f32, picked: bool, focused: bool) {
        let t = self.theme.get();
        let tb = self.table.borrow();
        let (text, soft) = if picked && t.contrast {
            (t.on_pick, t.on_pick)
        } else {
            (t.text, t.soft)
        };
        if picked {
            c.fill(area(0., 2., w, ROW - 4.), 8., t.pick);
            if focused {
                c.frame(area(0., 2., w, ROW - 4.), 8., 0, t.accent, 1.5)
            }
        }
        let two = |left: f32, head: &str, low: &str, right: &str, dim: bool| {
            let rw = if right.is_empty() {
                0.
            } else {
                width(right, 14., false) + 4.
            };
            c.text(
                right,
                area(w - 16. - rw, 10., rw + 2., 20.),
                &ink(14., soft),
            );
            c.text(
                &rows::middle(head, 16., false, w - left - rw - 28.),
                area(left, 7., w - left - rw - 24., 24.),
                &ink(16., if dim { soft } else { text }),
            );
            c.text(low, area(left, 31., w - left - 16., 20.), &ink(14., soft));
        };
        let name = |p: &Path| clean(&p.file_name().unwrap_or_default().to_string_lossy());
        let over = (picked && t.contrast).then_some(text);
        match tb.desk {
            Desk::Look(3) => {
                let Some(b) = tb.board.big.get(n) else { return };
                c.kind(b.kind, 12., 12., &t, over);
                two(
                    58.,
                    &name(&b.path),
                    &self.place(b.path.parent().unwrap_or(&b.path)),
                    &say::size(b.size),
                    false,
                )
            }
            Desk::Look(card) => {
                let Some(m) = tb.draft.as_ref().and_then(|d| d.plan.moves.get(n)) else {
                    return;
                };
                let on = tb.picks[n];
                tick(c, &t, area(14., (ROW - 20.) / 2., 20., 20.), on);
                two(
                    48.,
                    &name(&m.from),
                    &self.move_words(card, m),
                    &say::size(m.mark.size),
                    !on,
                )
            }
            Desk::Past => {
                let Some(j) = tb.board.past.get(n) else {
                    return;
                };
                let (a, b) = self.past_words(j);
                c.kind(
                    if j.plan.card == 1 {
                        Kind::Folder
                    } else {
                        Kind::Bundle
                    },
                    12.,
                    12.,
                    &t,
                    over,
                );
                two(58., &a, &b, "", false)
            }
            _ => (),
        }
    }
    pub fn neat_toggle(&self, n: usize) {
        {
            let mut t = self.table.borrow_mut();
            if !matches!(t.desk, Desk::Look(0..=2)) {
                return;
            }
            let Some(p) = t.picks.get_mut(n) else { return };
            *p = !*p
        }
        unsafe {
            NotifyWinEvent(
                EVENT_OBJECT_NAMECHANGE,
                self.ctl(id::N_LIST),
                OBJID_CLIENT,
                n as i32 + 1,
            )
        }
        self.fill_neat()
    }
    fn begin(&self, o: Order) {
        self.table.borrow_mut().board.last = None;
        self.neat.board.lock().unwrap().last = None;
        self.neat.send(o);
        self.desk(Desk::Work)
    }
    fn neat_go(&self) {
        let plan = {
            let t = self.table.borrow();
            let Some(d) = &t.draft else { return };
            let mut p = d.plan.clone();
            let mut on = t.picks.iter();
            p.moves.retain(|_| *on.next().unwrap_or(&false));
            p
        };
        if plan.moves.is_empty() {
            return self.say("옮길 파일을 먼저 골라 주세요.");
        }
        // 보관함은 OneDrive 밖에 있어서 나누기와 결과가 다르다.
        let (bit, words) = if plan.card == 1 {
            (
                1,
                "여기서 옮기면 같은 계정을 쓰는 다른 기기에서도 똑같이 옮겨져요. 되돌리면 다른 기기에서도 돌아와요.\n\n이 안내는 한 번만 보여요.",
            )
        } else {
            (
                2,
                "보관함은 OneDrive 밖에 있어요. 치운 파일은 이 PC의 보관함에만 남고, 같은 계정을 쓰는 다른 기기와 OneDrive 웹에서는 없어져요. 되돌리면 다시 올라가요.\n\n이 안내는 한 번만 보여요.",
            )
        };
        if synced(&plan.dir) && self.set.borrow().cloud_told & bit == 0 {
            let sure = self.choose(
                "OneDrive 안의 폴더예요",
                words,
                &["그만두기", "알겠어요, 옮기기"],
            );
            if sure != Some(1) {
                return;
            }
            self.set.borrow_mut().cloud_told |= bit;
            self.save()
        }
        self.begin(Order::Run(plan))
    }
    pub fn neat_back(&self) {
        let desk = self.table.borrow().desk;
        match desk {
            Desk::Cards => {
                self.neat.rest();
                self.act(id::TAB_FIND)
            }
            Desk::Work => self.say("옮기는 중이에요. 멈추려면 ‘그만하기’를 눌러 주세요."),
            _ => {
                self.desk(Desk::Cards);
                self.survey()
            }
        }
    }
    pub fn neat_act(&self, what: i32) {
        match what {
            id::N_DIR | id::N_DOWN => {
                let p = if what == id::N_DOWN {
                    self.places
                        .0
                        .iter()
                        .find(|p| p.0 == "다운로드")
                        .map(|p| p.1.clone())
                } else {
                    self.hold.set(self.hold.get() + 1);
                    let p = pick_folder(self.h, "정리할 폴더를 골라 주세요");
                    self.hold.set(self.hold.get() - 1);
                    p
                };
                let Some(p) = p else { return };
                match allow(&p) {
                    Ok(d) => {
                        self.set.borrow_mut().tidy = Some(d.clone());
                        self.save();
                        self.neat.send(Order::Look(d))
                    }
                    Err(why) => {
                        self.choose("이 폴더는 정리할 수 없어요", why, &["알겠어요"]);
                    }
                }
            }
            n if id::N_CARDS.contains(&n) => {
                let n = (n - id::N_CARDS[0]) as u8;
                let ok = {
                    let mut t = self.table.borrow_mut();
                    if n == 3 {
                        !t.board.big.is_empty()
                    } else {
                        match t.board.drafts[n as usize].clone() {
                            Some(d) if !d.plan.moves.is_empty() || !d.left.is_empty() => {
                                // 설치 파일은 하나씩 고르게 한다.
                                t.picks = vec![n != 2; d.plan.moves.len()];
                                t.draft = Some(d);
                                true
                            }
                            _ => false,
                        }
                    }
                };
                if ok {
                    self.desk(Desk::Look(n));
                    unsafe {
                        let item = LVITEMW {
                            state: LVIS_SELECTED | LVIS_FOCUSED,
                            stateMask: LVIS_SELECTED | LVIS_FOCUSED,
                            ..Default::default()
                        };
                        let l = self.ctl(id::N_LIST);
                        SendMessageW(l, LVM_SETITEMSTATE, 0, &item as *const _ as isize);
                        SendMessageW(l, LVM_ENSUREVISIBLE, 0, 0);
                    }
                } else {
                    let t = self.table.borrow();
                    let done = if n == 3 {
                        t.board.survey.is_some()
                    } else {
                        t.board.drafts[n as usize].is_some()
                    };
                    drop(t);
                    self.say(if done {
                        "여기에는 해당하는 파일이 없어요."
                    } else {
                        "아직 세는 중이에요. 잠시만요."
                    })
                }
            }
            id::N_ALL => {
                {
                    let mut t = self.table.borrow_mut();
                    let on = t.chosen() != t.picks.len();
                    t.picks.fill(on)
                }
                self.fill_neat()
            }
            id::N_GO => self.neat_go(),
            id::N_STOP => {
                self.neat.halt();
                self.say("지금 파일까지만 하고 멈출게요.")
            }
            id::N_PAST => self.desk(Desk::Past),
            id::N_BACK | id::N_OK => self.neat_back(),
            id::N_RESUME | id::N_UNDO | id::N_EMPTY => {
                let t = self.table.borrow();
                let desk = t.desk;
                let j = match desk {
                    Desk::Stuck => t.stuck(),
                    Desk::Done => {
                        let s = t.board.last.as_ref().map(|l| l.stamp);
                        t.board.past.iter().find(|j| Some(j.stamp) == s)
                    }
                    _ => self.picked_row().and_then(|n| t.board.past.get(n)),
                };
                let Some((stamp, n, back)) = j.map(|j| (j.stamp, j.moved(), j.backward())) else {
                    drop(t);
                    return self.say("먼저 위에서 정리 하나를 골라 주세요.");
                };
                drop(t);
                match what {
                    id::N_RESUME if !back => self.begin(Order::Resume(stamp)),
                    id::N_RESUME | id::N_UNDO => self.begin(Order::Undo(stamp)),
                    _ => {
                        let sure = self.choose(
                            &format!("{}개를 휴지통으로 보낼까요?", say::many(n)),
                            "이 정리는 더 이상 파인더에서 되돌릴 수 없어요. 되찾으려면 Windows 휴지통에서 복원해야 해요.",
                            &["그대로 두기", "휴지통으로 보내기"],
                        );
                        if sure == Some(1) {
                            self.begin(Order::Empty(stamp))
                        }
                    }
                }
            }
            id::N_OPEN => {
                let t = self.table.borrow();
                let top = t
                    .board
                    .past
                    .iter()
                    .filter(|j| j.moved() > 0)
                    .find_map(|j| j.plan.room.clone())
                    .or_else(|| self.tidy_dir().map(|d| vault_of(&d).join("x")));
                drop(t);
                if !top.is_some_and(|t| reveal(&plain(&t)) || t.parent().is_some_and(reveal)) {
                    self.say("보관함 폴더를 열지 못했어요.")
                }
            }
            act::N_REVEAL => {
                let t = self.table.borrow();
                let p = self.picked_row().and_then(|n| match t.desk {
                    Desk::Look(3) => t.board.big.get(n).map(|b| b.path.clone()),
                    Desk::Look(_) => t.draft.as_ref()?.plan.moves.get(n).map(|m| m.from.clone()),
                    _ => t.board.past.get(n)?.plan.room.clone(),
                });
                drop(t);
                if let Some(p) = p
                    && !reveal(&p)
                {
                    self.say("폴더를 열지 못했어요. 그사이 옮겨졌을 수 있어요.")
                }
            }
            act::N_TOGGLE => {
                if let Some(n) = self.picked_row() {
                    self.neat_toggle(n)
                }
            }
            _ => (),
        }
    }
}
pub fn tick(c: &Canvas, t: &Theme, b: Area, on: bool) {
    if on {
        c.fill(b, 5., t.accent);
        let (x, y) = (b.x, b.y);
        c.shape(
            &[(x + 4.5, y + 10.5), (x + 8.5, y + 14.5), (x + 15.5, y + 6.)],
            0,
            t.on_accent,
            2.2,
        )
    } else {
        c.frame(b, 5., t.field, t.soft, 1.5)
    }
}
