//! 검색 세대와 작업 취소를 관리하고 가상 목록에 표시할 결과를 만든다.

use crate::{query::*, scan::*};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

pub fn unit(n: u64) -> String {
    for (x, u) in [(1 << 30, "GiB"), (1 << 20, "MiB"), (1024, "KiB")] {
        if n >= x {
            return format!("{:.2} {u}", n as f64 / x as f64);
        }
    }
    format!("{n} B")
}

pub fn date(n: i64) -> String {
    use windows_sys::Win32::{
        Foundation::*, Storage::FileSystem::FileTimeToLocalFileTime,
        System::Time::FileTimeToSystemTime,
    };
    let t = FILETIME {
        dwLowDateTime: n as _,
        dwHighDateTime: (n >> 32) as _,
    };
    let mut l = FILETIME::default();
    let mut s = SYSTEMTIME::default();
    unsafe {
        FileTimeToLocalFileTime(&t, &mut l);
        FileTimeToSystemTime(&l, &mut s);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute
    )
}

#[derive(Default, Clone)]
pub struct Line {
    pub index: Option<usize>,
    pub title: String,
    pub size: u64,
    pub kind: String,
    pub detail: String,
    pub group: usize,
}

#[derive(Clone, Default)]
pub struct PhotoInfo {
    pub taken: String,
    pub device: String,
    pub conflict: bool,
}
pub type TextIndex = Arc<std::collections::BTreeMap<crate::collections::Key, String>>;
pub type Photos = Arc<std::collections::BTreeMap<crate::collections::Key, PhotoInfo>>;
#[derive(Default)]
pub struct Page {
    pub texts: TextIndex,
    pub photos: Photos,
    pub gallery: Option<crate::visual::Gallery>,
    pub preview: Option<crate::music::Preview>,
    pub order: Vec<usize>,
    pub rows: Arc<Rows>,
    pub items: Vec<Line>,
    pub summary: String,
    pub note: String,
}

impl Page {
    pub fn len(&self) -> usize {
        self.order.len() + self.items.len()
    }
    pub fn line(&self, n: usize) -> Option<std::borrow::Cow<'_, Line>> {
        if let Some(&i) = self.order.get(n) {
            Some(std::borrow::Cow::Owned(Line {
                index: Some(i),
                size: self.rows[i].meta.size,
                ..Default::default()
            }))
        } else {
            self.items.get(n).map(std::borrow::Cow::Borrowed)
        }
    }
    pub fn file(&self, l: &Line) -> Option<&Entry> {
        l.index.map(|i| self.rows[i].as_ref())
    }
    pub fn cell(&self, n: usize, k: i32) -> String {
        let Some(l) = self.line(n) else {
            return String::new();
        };
        let r = self.file(&l);
        match k {
            0 if l.title.is_empty() => r
                .map(|r| {
                    r.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                })
                .unwrap_or_default(),
            0 => l.title.clone(),
            1 => unit(l.size),
            2 if l.kind.is_empty() => r.map(|r| r.role.label().into()).unwrap_or_default(),
            2 => l.kind.clone(),
            3 => r.map(|r| date(r.meta.modified)).unwrap_or_default(),
            _ => r.map(|r| show(&r.path)).unwrap_or_else(|| l.detail.clone()),
        }
    }
    pub fn detail(&self, n: usize) -> String {
        let Some(l) = self.line(n) else {
            return self.note.clone();
        };
        let mut s = format!(
            "{}\r\n{}\r\n{} 바이트\r\n{}",
            self.cell(n, 2),
            self.cell(n, 0),
            l.size,
            l.detail
        );
        if let Some(r) = self.file(&l) {
            s += &format!(
                "\r\n할당 {} 바이트\r\n링크 {}개 · 속성 {:X}\r\n{}\r\n{}",
                r.meta.alloc,
                r.meta.links,
                r.meta.attrs,
                date(r.meta.modified),
                show(&r.path)
            );
        }
        s
    }
}

#[derive(Default, Clone)]
pub struct View {
    pub texts: TextIndex,
    pub photos: Photos,
    pub engine: PathBuf,
    pub output: PathBuf,
    pub ocr_page: Option<u16>,
    pub dictionary: Arc<crate::classify::Dictionary>,
    pub book: crate::collections::Book,
    pub acoustic: bool,
    pub mode: u16,
    pub text: String,
    pub col: i32,
    pub desc: bool,
    pub roots: Roots,
    pub selected: HashSet<PathBuf>,
    pub keep: HashSet<PathBuf>,
    pub omit: HashSet<PathBuf>,
    pub destination: Option<PathBuf>,
    pub target: String,
    pub two: bool,
    pub relax: bool,
    pub content: String,
}

pub fn render(rows: Arc<Rows>, report: &Report, v: &View, c: &Control) -> Result<Page, String> {
    if matches!(v.mode, 124 | 125) {
        let r = rows
            .iter()
            .find(|r| v.selected.contains(&r.path))
            .ok_or("원본 미확인")?;
        let note = crate::converter::convert(r, &v.engine, &v.output, v.ocr_page, &v.roots, c)?;
        return Ok(Page {
            rows,
            summary: "새 사본 1개 · 상세 확인".into(),
            note,
            ..Default::default()
        });
    }
    if matches!(v.mode, 60 | 61 | 99) {
        return crate::visual::render(rows, v, c);
    }
    if v.mode == 53 {
        return crate::music::render(rows, v, c);
    }
    if (48..=50).contains(&v.mode) {
        return crate::docs::render(rows, report, v, c);
    }
    if v.mode == 120 {
        let mut page = Page {
            rows,
            ..Default::default()
        };
        v.dictionary.search(&mut page, &v.text, c)?;
        return Ok(page);
    }
    let q = Query::parse(&v.text)?;
    let mut found = Vec::with_capacity(rows.len().min(16384));
    let mut issues = std::borrow::Cow::Borrowed(report);
    let needle = if v.content.is_empty() {
        String::new()
    } else {
        fold(&v.content)
    };
    for (i, r) in rows.iter().enumerate() {
        if i % 2048 == 0 && !c.tick(0) {
            return Err("취소".into());
        }
        if !q.with_view(r, v) || (!v.selected.is_empty() && !v.selected.contains(&r.path)) {
            continue;
        }
        if !needle.is_empty() {
            match r.plain(&needle, c) {
                Ok(true) => (),
                Ok(false) => continue,
                Err(s) => {
                    issues.to_mut().issue(s);
                    continue;
                }
            }
        }
        found.push(i)
    }
    let mut p = Page {
        rows,
        ..Default::default()
    };
    p.summary = format!("결과 {}개", found.len());
    p.note = "목록에서 파일을 선택하면 경로와 크기가 표시됩니다.\r\n\r\n검색 예시\r\nㄷㅋ\r\next:txt,md -백업\r\nsize:>500MiB\r\n수정일:최근30일\r\n태그:여행 분류:미검토".into();
    match v.mode {
        68 | 78 | 79 | 83..=85 => crate::collections::render(&mut p, v, report, &found, c)?,
        96 => crate::docs::related::find(&mut p, &found, v, c)?,
        97 => crate::docs::lesson::check(&mut p, &found, &resolved(&v.roots), report, c)?,
        98 => crate::classify::inspect(&mut p, &found, c)?,
        95 => crate::visual::analyse(&mut p, &found, v, c)?,
        11 => crate::space::capacity(&mut p, v, &found),
        13 | 31 | 42 => crate::plan::build(&mut p, v, &found, report, c)?,
        12 => crate::space::pair(&mut p, v, &found, c, !issues.issues.is_empty())?,
        _ => p.order = found,
    }
    if v.col >= 0 {
        let rows = &p.rows;
        p.order.sort_unstable_by(|&a, &b| {
            let (x, y) = (&rows[a], &rows[b]);
            let ord = match v.col {
                1 => x.meta.size.cmp(&y.meta.size),
                2 => x.role.cmp(&y.role),
                3 => x.meta.modified.cmp(&y.meta.modified),
                4 => x.key.cmp(&y.key),
                _ => x.name.cmp(&y.name),
            };
            if v.desc { ord.reverse() } else { ord }
        });
        p.items.sort_unstable_by(|a, b| {
            let x = a.index.map(|i| &rows[i]);
            let y = b.index.map(|i| &rows[i]);
            let ord = match v.col {
                1 => a.size.cmp(&b.size),
                2 => a
                    .kind
                    .cmp(&b.kind)
                    .then_with(|| x.map(|r| r.role).cmp(&y.map(|r| r.role))),
                3 => x.map(|r| r.meta.modified).cmp(&y.map(|r| r.meta.modified)),
                4 => x.map(|r| &r.key).cmp(&y.map(|r| &r.key)),
                _ => a
                    .title
                    .cmp(&b.title)
                    .then_with(|| x.map(|r| &r.name).cmp(&y.map(|r| &r.name))),
            };
            if v.desc { ord.reverse() } else { ord }
        })
    }
    if q.needs_text() {
        p.summary += &format!(" · 이번 본문 색인 {}개에서 확인", v.texts.len());
        p.note += "\r\n먼저 교재 본문으로 관련본 찾기를 실행하세요. 제목은 첫 문단 추정, 본문은 문단 안에서 찾습니다. 대소문자를 구별하지 않으므로 실제 차이는 문서 비교에서 확인하세요.";
    }
    if q.needs_photo() {
        p.summary += &format!(" · 이번 사진 분석 {}개에서 확인", v.photos.len());
        p.note += "\r\n촬영일과 기기 조건은 이번에 해독한 사진만 검사합니다. 검색칸을 비우고 사진 날짜·유사 후보 분석을 먼저 실행하세요. 날짜 충돌은 별도 조건입니다.";
    }
    if !issues.issues.is_empty() {
        let s = issues.summary();
        p.summary += &format!(" · 일부 결과  {s}");
        p.note += &format!("\r\n\r\n누락 및 제외\r\n{s}");
    }
    Ok(p)
}

pub enum Event {
    Offline,
    Tile(usize, Option<Vec<u32>>),
    Analysis(u64, u16, Result<Arc<Page>, String>),
    Progress(usize, String),
    Ready(Arc<Rows>, Report, bool),
    Page(Result<Arc<Page>, String>),
    Changed,
}

pub type Packet = (u64, Event);
fn wake(window: usize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
    if window != 0 {
        unsafe {
            PostMessageW(window as _, WM_APP + 3, 0, 0);
        }
    }
}
type Work = Box<dyn FnOnce() + Send>;
pub struct Jobs {
    pending: [Option<Work>; 4],
    pub window: usize,
    pub tx: SyncSender<Packet>,
    pub rx: Receiver<Packet>,
    pub id: u64,
    pub view_id: u64,
    pub scan: Control,
    pub filter: Control,
    pub tile_id: u64,
    thumbnail: Control,
    pub analysis: Control,
    pub analysing: bool,
    pub recent: Option<Arc<Page>>,
    pub analysis_id: u64,
    pub rows: Arc<Rows>,
    pub report: Report,
    pub done: bool,
    pub gate: Arc<Mutex<()>>,
    workers: Vec<thread::JoinHandle<()>>,
}

impl Default for Jobs {
    fn default() -> Self {
        let (tx, rx) = sync_channel(6);
        Self {
            window: 0,
            tx,
            rx,
            id: 0,
            view_id: 0,
            scan: Control::default(),
            filter: Control::default(),
            tile_id: 0,
            thumbnail: Default::default(),
            analysis: Control::default(),
            analysing: false,
            recent: None,
            analysis_id: 0,
            rows: Arc::default(),
            report: Report::default(),
            done: false,
            gate: Arc::default(),
            pending: Default::default(),
            workers: vec![],
        }
    }
}

impl Jobs {
    pub fn reap(&mut self) {
        self.workers.retain(|w| !w.is_finished());
        for slot in &mut self.pending {
            if self.workers.len() >= 6 {
                break;
            }
            if let Some(work) = slot.take() {
                self.workers.push(thread::spawn(work))
            }
        }
    }
    pub fn waiting(&self) -> bool {
        self.pending.iter().any(Option::is_some)
    }
    // 종류마다 최신 요청만 남긴다. 취소된 I/O가 끝나기 전에 스레드가 폭증하지 않게 한다.
    fn schedule(&mut self, slot: usize, work: impl FnOnce() + Send + 'static) {
        self.pending[slot] = Some(Box::new(work));
        self.reap();
    }
    pub fn cancel_tile(&mut self) {
        self.pending[2] = None;
        self.thumbnail.cancel();
        self.tile_id += 1;
    }
    pub fn tile(&mut self, i: usize, r: Arc<Entry>) {
        self.cancel_tile();
        self.thumbnail = Control {
            pause: self.scan.pause.clone(),
            quiet: self.scan.quiet.clone(),
            ..Default::default()
        };
        let (c, tx, id, gate, window) = (
            self.thumbnail.clone(),
            self.tx.clone(),
            self.tile_id,
            self.gate.clone(),
            self.window,
        );
        self.schedule(2, move || {
            let Ok(_guard) = gate.lock() else { return };
            if !c.tick(0) {
                return;
            }
            let bits = crate::visual::tile(&r, &c);
            if c.tick(0) {
                let _ = tx.send((id, Event::Tile(i, bits)));
                wake(window)
            }
        });
    }
    pub fn cancel_analysis(&mut self) {
        self.pending[3] = None;
        self.analysis.cancel();
        self.analysing = false;
        self.analysis_id += 1;
        self.recent = None;
    }
    pub fn analyse(&mut self, v: View) {
        self.cancel_analysis();
        self.analysing = true;
        self.analysis = Control {
            pause: self.scan.pause.clone(),
            quiet: self.scan.quiet.clone(),
            ..Default::default()
        };
        let (c, id, view, rows, rep, tx, window, gate) = (
            self.analysis.clone(),
            self.analysis_id,
            self.view_id,
            self.rows.clone(),
            self.report.clone(),
            self.tx.clone(),
            self.window,
            self.gate.clone(),
        );
        self.schedule(3, move || {
            use windows_sys::Win32::System::Threading::*;
            unsafe {
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            let Ok(_lock) = gate.lock() else { return };
            if !c.tick(0) {
                return;
            }
            let p = render(rows, &rep, &v, &c);
            if c.tick(0) {
                let _ = tx.send((id, Event::Analysis(view, v.mode, p.map(Arc::new))));
                wake(window)
            }
        });
    }
    pub fn stop(&mut self) {
        self.cancel_tile();
        self.cancel_analysis();
        self.pending = Default::default();
        self.scan.cancel();
        self.filter.cancel();
        for w in &self.workers {
            w.thread().unpark()
        }
        self.id += 1;
        self.view_id += 1;
        self.done = false;
    }
    pub fn close(&mut self) {
        self.stop();
        let (_, empty) = sync_channel(1);
        self.rx = empty;
        // 취소된 자식의 정리는 워커가 맡는다. 창 스레드는 느린 I/O를 기다리지 않는다.
        self.workers.clear();
    }
    pub fn start(&mut self, roots: Roots, mut expected: Report) {
        self.stop();
        self.rows = Arc::default();
        self.report = Report::default();
        self.scan = Control {
            quiet: self.scan.quiet.clone(),
            ..Default::default()
        };
        let (c, id, tx) = (self.scan.clone(), self.id, self.tx.clone());
        let window = self.window;
        self.schedule(1, move || {
            expected
                .ids
                .retain(|(p, _)| roots.iter().any(|(root, r)| root == p && *r != Role::Skip));
            if roots.iter().any(|(p, _)| local(p).is_err()) || !expected.valid() {
                let _ = tx.send((id, Event::Offline));
                wake(window);
                return;
            }
            let roots = resolved(&roots);
            let watch = Watch::start(&roots);
            let mut rows = vec![];
            let mut last = Instant::now();
            let mut report = scan(&roots, &c, |batch, r| {
                rows.extend(batch);
                if r.count == 1 || last.elapsed().as_millis() > 300 {
                    let _ = tx.try_send((id, Event::Progress(r.count, r.summary())));
                    let _ =
                        tx.try_send((id, Event::Ready(Arc::new(rows.clone()), r.clone(), false)));
                    wake(window);
                    last = Instant::now()
                }
            });
            if !c.tick(0) {
                return;
            }
            if watch.failed() {
                report.issue("감시 실패·수동 재검사")
            }
            if tx
                .send((id, Event::Ready(Arc::new(rows), report.clone(), true)))
                .is_err()
            {
                return;
            }
            wake(window);
            while !roots.is_empty() && !c.stop.load(std::sync::atomic::Ordering::Relaxed) {
                thread::park_timeout(Duration::from_millis(450));
                if c.stop.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let reconnected = roots.iter().any(|(p, r)| {
                    *r != Role::Skip
                        && !report.ids.iter().any(|(d, _)| p == d)
                        && crate::scan::available(p)
                });
                if watch.changed() || !report.valid() || reconnected {
                    let _ = tx.send((id, Event::Changed));
                    wake(window);
                    break;
                }
            }
        });
    }
    pub fn refresh(&mut self, v: View) {
        self.filter.cancel();
        self.view_id += 1;
        let quick = matches!(v.mode, 10 | 68 | 78 | 79 | 83..=85) && v.content.is_empty();
        self.filter = Control {
            quiet: if quick {
                Default::default()
            } else {
                self.scan.quiet.clone()
            },
            pause: if quick {
                Default::default()
            } else {
                self.scan.pause.clone()
            },
            ..Default::default()
        };
        let (c, tx, id, rows, report, gate) = (
            self.filter.clone(),
            self.tx.clone(),
            self.view_id,
            self.rows.clone(),
            self.report.clone(),
            self.gate.clone(),
        );
        let window = self.window;
        self.schedule(0, move || {
            let _guard = if quick { None } else { gate.lock().ok() };
            if !quick && _guard.is_none() {
                return;
            }
            if !c.tick(0) {
                return;
            }
            let p = render(rows, &report, &v, &c);
            if c.tick(0) {
                let _ = tx.send((id, Event::Page(p.map(Arc::new))));
                wake(window);
            }
        });
    }
}

#[test]
fn f08_latest_request_only() {
    use std::sync::Barrier;
    let mut j = Jobs::default();
    let b = Arc::new(Barrier::new(7));
    for _ in 0..6 {
        let barrier = b.clone();
        j.schedule(0, move || {
            barrier.wait();
        });
    }
    let (tx, rx) = sync_channel(1);
    for n in 0..100 {
        let sender = tx.clone();
        j.schedule(0, move || {
            sender.try_send(n).unwrap();
        });
    }
    b.wait();
    assert!(j.waiting());
    assert_eq!(j.workers.len(), 6);
    for worker in j.workers.drain(..) {
        worker.join().unwrap();
    }
    j.reap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), 99);
}
