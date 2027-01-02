//! 목록을 기억하고 바뀐 것을 따라간다. 한 스레드는 이름을, 다른 스레드는 문서 속 글자를 맡는다.
use crate::{docs::text, list::*, scan, seal::*};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStringExt,
        fs::{FileExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*},
        mpsc::{Receiver, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{IO::*, Power::*, Threading::*},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const CHANGED: u32 = WM_APP + 21;
const LIST: &str = "list.dat";
const MAX: u64 = 1 << 30;

#[derive(Clone, Default, Debug)]
pub struct Status {
    pub loading: bool,
    pub walking: bool,
    pub files: usize,
    /// 글자를 읽을 수 있는 문서 수와 이미 확인한 수.
    pub docs: usize,
    pub done: usize,
    pub unread: BTreeMap<State, usize>,
    pub cloud: usize,
    pub links: usize,
    pub denied: usize,
    pub offline: Vec<PathBuf>,
    pub rest: &'static str,
    pub notice: String,
}

struct Store {
    file: File,
    round: u64,
    end: u64,
}
pub struct Shared {
    pub dir: PathBuf,
    seal: Seal,
    list: Mutex<Arc<List>>,
    version: AtomicU64,
    roots: Mutex<Vec<Root>>,
    status: Mutex<Status>,
    text: RwLock<Option<Store>>,
    window: AtomicUsize,
    stop: AtomicBool,
    pause: AtomicBool,
    dirty: AtomicBool,
    walking: AtomicBool,
    wake: Event,
    eager: bool,
    /// 켜진 만큼 그림 속 글자도 읽는다.
    pub pictures: AtomicBool,
}

struct Event(HANDLE);
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Event {
    fn new() -> Self {
        Self(unsafe { CreateEventW(null(), 0, 0, null()) })
    }
    fn set(&self) {
        unsafe {
            SetEvent(self.0);
        }
    }
}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

enum Order {
    Roots,
    Clear,
    Again,
}
pub struct Engine {
    pub shared: Arc<Shared>,
    tx: Sender<Order>,
    threads: Vec<JoinHandle<()>>,
}

fn text_name(round: u64) -> String {
    format!("text-{round}.dat")
}

impl Shared {
    pub fn list(&self) -> Arc<List> {
        self.list.lock().unwrap().clone()
    }
    pub fn roots(&self) -> Vec<Root> {
        self.roots.lock().unwrap().clone()
    }
    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
    pub fn version(&self) -> u64 {
        self.version.load(Acquire)
    }
    pub fn paused(&self) -> bool {
        self.pause.load(Relaxed)
    }
    pub fn rest(&self, on: bool) {
        self.pause.store(on, Relaxed);
        self.tell()
    }
    pub fn seal(&self) -> &Seal {
        &self.seal
    }
    fn tell(&self) {
        let h = self.window.load(Relaxed);
        if h != 0 {
            unsafe {
                PostMessageW(h as _, CHANGED, 0, 0);
            }
        }
    }
    fn publish(&self, tree: &List) {
        *self.list.lock().unwrap() = Arc::new(tree.clone());
        self.version.fetch_add(1, Release);
        self.dirty.store(true, Relaxed);
        self.count();
        self.tell()
    }
    fn count(&self) {
        let (list, roots) = (self.list(), self.roots());
        let pictures = self.pictures.load(Relaxed);
        let mut s = Status::default();
        for f in &list.0 {
            let body = reads(&roots, &f.path);
            s.files += f.rows.len();
            for r in &f.rows {
                s.cloud += (r.flags & CLOUD != 0) as usize;
                if !body || r.flags & CLOUD != 0 || !wanted(f, r, pictures) {
                    continue;
                }
                s.docs += 1;
                if let Some(b) = r.body.get() {
                    s.done += 1;
                    if !b.state.read() {
                        *s.unread.entry(b.state).or_default() += 1
                    }
                }
            }
        }
        let mut now = self.status.lock().unwrap();
        (now.files, now.docs, now.done, now.unread, now.cloud) =
            (s.files, s.docs, s.done, s.unread, s.cloud);
    }
    /// 잠긴 글자를 읽는다. 파일이 바뀌었거나 다른 조각이면 아무것도 돌려주지 않는다.
    pub fn text(&self, b: &Body) -> Option<String> {
        if b.len == 0 {
            return None;
        }
        let mut raw = vec![0; b.len as usize];
        {
            let store = self.text.read().unwrap();
            let store = store.as_ref()?;
            let mut done = 0;
            while done < raw.len() {
                match store.file.seek_read(&mut raw[done..], b.at + done as u64) {
                    Ok(n) if n > 0 => done += n,
                    _ => return None,
                }
            }
        }
        let z = self.seal.unlock(&b.id.to_le_bytes(), raw).ok()?;
        let mut s = String::new();
        flate2::read::DeflateDecoder::new(&z[..])
            .take(8 << 20)
            .read_to_string(&mut s)
            .ok()?;
        Some(s)
    }
    fn keep(&self, s: &str) -> io::Result<(u64, u64, u32)> {
        let mut z = vec![];
        flate2::read::DeflateEncoder::new(s.as_bytes(), flate2::Compression::fast())
            .read_to_end(&mut z)?;
        let mut id = [0; 8];
        random(&mut id)?;
        let sealed = self.seal.lock(&id, &z)?;
        let mut store = self.text.write().unwrap();
        let store = store.as_mut().ok_or(io::ErrorKind::NotFound)?;
        let at = store.end;
        let mut done = 0;
        while done < sealed.len() {
            done += store.file.seek_write(&sealed[done..], at + done as u64)?
        }
        store.end += sealed.len() as u64;
        Ok((u64::from_le_bytes(id), at, sealed.len() as u32))
    }
    fn open_text(&self, round: u64, fresh: bool) -> io::Result<u64> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(fresh)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.dir.join(text_name(round)))?;
        let end = file.metadata()?.len();
        *self.text.write().unwrap() = Some(Store { file, round, end });
        Ok(end)
    }
    /// 차지하는 디스크 크기.
    pub fn bytes(&self) -> u64 {
        fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some(fs::metadata(e.path()).ok()?.len()))
            .sum()
    }
    fn save(&self, tree: &List) {
        let round = {
            let t = self.text.read().unwrap();
            let Some(t) = t.as_ref() else { return };
            // 글자가 디스크에 닿은 다음에만 그 위치를 목록에 적는다.
            if t.file.sync_data().is_err() {
                return;
            }
            t.round
        };
        self.dirty.store(false, Relaxed);
        let plain = pack(&self.roots(), tree, round);
        let mut z = vec![];
        let ok = flate2::read::DeflateEncoder::new(&plain[..], flate2::Compression::fast())
            .read_to_end(&mut z)
            .is_ok()
            && self.seal.save(&self.dir, LIST, &z).is_ok();
        if !ok {
            self.status.lock().unwrap().notice =
                "목록을 저장하지 못했어요. 디스크 공간을 확인해 주세요.".into();
            self.dirty.store(true, Relaxed)
        }
    }
    fn load(&self) -> Option<(Vec<Root>, List, u64)> {
        let z = self.seal.load(&self.dir, LIST, MAX).ok()?;
        let mut plain = vec![];
        flate2::read::DeflateDecoder::new(&z[..])
            .take(MAX * 2)
            .read_to_end(&mut plain)
            .ok()?;
        unpack(&plain)
    }
    fn forget_files(&self) {
        *self.text.write().unwrap() = None;
        for e in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n == LIST || n.starts_with("text-") && n.ends_with(".dat") {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    /// 사라진 문서의 글자를 버리고 남은 것만 새 파일에 옮긴다.
    fn tidy_text(&self, tree: &mut List) -> io::Result<()> {
        let (round, end) = match self.text.read().unwrap().as_ref() {
            Some(t) => (t.round, t.end),
            None => return Ok(()),
        };
        let live = tree
            .0
            .iter()
            .flat_map(|f| &f.rows)
            .filter_map(|r| r.body.get())
            .map(|b| b.len as u64)
            .sum::<u64>();
        if live == end {
            return Ok(());
        }
        let path = self.dir.join(text_name(round + 1));
        let mut out = io::BufWriter::new(File::create(&path)?);
        let mut at = 0;
        let mut next = List::default();
        {
            let store = self.text.read().unwrap();
            let Some(store) = store.as_ref() else {
                return Ok(());
            };
            for f in &tree.0 {
                let mut g = Folder::new(f.path.clone());
                for r in &f.rows {
                    g.add(
                        f.raw(r),
                        r.size,
                        (r.modified, r.created),
                        r.kind == Kind::Folder,
                        r.flags,
                    );
                    let Some(b) = r.body.get() else { continue };
                    let mut body = Body {
                        state: b.state,
                        id: b.id,
                        at,
                        len: b.len,
                        marks: b.marks.clone(),
                    };
                    if b.len > 0 {
                        let mut raw = vec![0; b.len as usize];
                        if store.file.seek_read(&mut raw, b.at)? != raw.len() {
                            continue;
                        }
                        out.write_all(&raw)?;
                        at += b.len as u64
                    } else {
                        body.at = 0
                    }
                    let _ = g.rows.last().unwrap().body.set(Arc::new(body));
                }
                next.0.push(Arc::new(g))
            }
        }
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        let old = text_name(round);
        self.open_text(round + 1, false)?;
        *tree = next;
        self.publish(tree);
        self.save(tree);
        if !self.dirty.load(Relaxed) {
            let _ = fs::remove_file(self.dir.join(old));
        }
        Ok(())
    }
}

/// 가장 안쪽이 아니라 하나라도 글자를 읽기로 한 곳이면 읽는다.
pub fn reads(roots: &[Root], p: &Path) -> bool {
    roots.iter().any(|r| r.body && p.starts_with(&r.path))
}
pub fn wanted(f: &Folder, r: &Row, pictures: bool) -> bool {
    match r.kind {
        Kind::Folder => false,
        Kind::Picture => pictures && crate::ocr::readable(&f.ext(r)),
        Kind::Document | Kind::Other | Kind::Program | Kind::Video => text::readable(&f.ext(r)),
        _ => false,
    }
}

impl Engine {
    pub fn start(dir: &Path, window: usize, eager: bool) -> io::Result<Self> {
        folder(dir)?;
        let (seal, fresh) = Seal::open(dir)?;
        let shared = Arc::new(Shared {
            dir: dir.into(),
            seal,
            list: Default::default(),
            version: AtomicU64::new(1),
            roots: Default::default(),
            status: Mutex::new(Status {
                loading: true,
                ..Default::default()
            }),
            text: RwLock::new(None),
            window: AtomicUsize::new(window),
            stop: AtomicBool::new(false),
            pause: AtomicBool::new(false),
            dirty: AtomicBool::new(false),
            walking: AtomicBool::new(true),
            wake: Event::new(),
            eager,
            pictures: AtomicBool::new(false),
        });
        let (tx, rx) = channel();
        let names = shared.clone();
        let bodies = shared.clone();
        Ok(Self {
            shared,
            tx,
            threads: vec![
                thread::spawn(move || Names::new(names).run(rx, fresh)),
                thread::spawn(move || read_bodies(&bodies)),
            ],
        })
    }
    fn send(&self, o: Order) {
        let _ = self.tx.send(o);
        self.shared.wake.set()
    }
    pub fn set_roots(&self, roots: Vec<Root>) {
        *self.shared.roots.lock().unwrap() = roots;
        self.shared.walking.store(true, Relaxed);
        self.shared.status.lock().unwrap().walking = true;
        self.send(Order::Roots)
    }
    pub fn clear(&self) {
        self.shared.roots.lock().unwrap().clear();
        self.send(Order::Clear)
    }
    pub fn again(&self) {
        self.send(Order::Again)
    }
    pub fn stop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.shared.wake.set();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.stop()
    }
}

/// Windows의 폴더 변경 알림 하나. 버퍼는 커널이 쓰는 동안 움직이지 않는다.
struct Watch {
    root: PathBuf,
    dir: File,
    event: Event,
    state: Box<OVERLAPPED>,
    buf: Box<[u32; 16384]>,
    live: bool,
}
impl Watch {
    fn new(root: &Path) -> Option<Self> {
        let dir = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY)
            .share_mode(7)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED)
            .open(long(root))
            .ok()?;
        let mut w = Self {
            root: root.into(),
            dir,
            event: Event::new(),
            state: Box::default(),
            buf: Box::new([0; 16384]),
            live: false,
        };
        w.arm().then_some(w)
    }
    fn arm(&mut self) -> bool {
        *self.state = OVERLAPPED {
            hEvent: self.event.0,
            ..Default::default()
        };
        self.live = unsafe {
            ReadDirectoryChangesW(
                self.dir.as_raw_handle(),
                self.buf.as_mut_ptr().cast(),
                size_of_val(&*self.buf) as _,
                1,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE,
                null_mut(),
                &mut *self.state,
                None,
            ) != 0
        };
        self.live
    }
    fn ready(&self) -> bool {
        unsafe { std::ptr::read_volatile(&self.state.Internal) != STATUS_PENDING as usize }
    }
    /// 바뀐 폴더를 모은다. 알림이 넘쳤으면 거짓을 돌려주어 전체를 다시 확인하게 한다.
    fn collect(&mut self, out: &mut BTreeSet<PathBuf>) -> bool {
        let mut n = 0;
        let ok =
            unsafe { GetOverlappedResult(self.dir.as_raw_handle(), &*self.state, &mut n, 0) != 0 };
        self.live = false;
        if !ok || n == 0 {
            self.arm();
            return false;
        }
        let words =
            unsafe { std::slice::from_raw_parts(self.buf.as_ptr().cast::<u16>(), n as usize / 2) };
        let mut at = 0;
        while at + 6 <= words.len() {
            let wide = |i: usize| (words[at + i + 1] as usize) << 16 | words[at + i] as usize;
            let (next, len) = (wide(0), wide(4) / 2);
            let Some(name) = words.get(at + 6..at + 6 + len) else {
                break;
            };
            let p = self.root.join(std::ffi::OsString::from_wide(name));
            if let Some(up) = p.parent() {
                out.insert(up.into());
            }
            if next == 0 {
                break;
            }
            at += next / 2
        }
        self.arm()
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        if self.live {
            let mut n = 0;
            unsafe {
                CancelIoEx(self.dir.as_raw_handle(), &*self.state);
                GetOverlappedResult(self.dir.as_raw_handle(), &*self.state, &mut n, 1);
            }
        }
    }
}

struct Walk {
    root: PathBuf,
    stack: Vec<PathBuf>,
    seen: Option<HashSet<PathBuf>>,
}
struct Names {
    s: Arc<Shared>,
    tree: List,
    walks: Vec<Walk>,
    watches: Vec<Watch>,
    touched: BTreeSet<PathBuf>,
    first_touch: Option<Instant>,
    last_touch: Instant,
    skipped: Skipped,
    shown: Instant,
    saved: Instant,
    fresh: bool,
}

/// 서로 안에 든 곳은 바깥 하나만 훑는다.
fn tops(roots: &[Root]) -> Vec<PathBuf> {
    let mut all = roots.iter().map(|r| r.path.clone()).collect::<Vec<_>>();
    all.sort();
    all.dedup();
    let copy = all.clone();
    all.retain(|p| !copy.iter().any(|q| q != p && p.starts_with(q)));
    all
}
fn hidden_below(root: &Path, p: &Path) -> bool {
    let Ok(rest) = p.strip_prefix(root) else {
        return true;
    };
    let mut at = root.to_path_buf();
    for c in rest {
        if closed(&at, &c.to_string_lossy()) {
            return true;
        }
        at.push(c)
    }
    false
}

impl Names {
    fn new(s: Arc<Shared>) -> Self {
        Self {
            s,
            tree: List::default(),
            walks: vec![],
            watches: vec![],
            touched: BTreeSet::new(),
            first_touch: None,
            last_touch: Instant::now(),
            skipped: Skipped::default(),
            shown: Instant::now(),
            saved: Instant::now(),
            fresh: false,
        }
    }
    fn run(mut self, rx: Receiver<Order>, fresh: bool) {
        self.restore(fresh);
        loop {
            if self.s.stop.load(Relaxed) {
                break;
            }
            while let Ok(o) = rx.try_recv() {
                self.obey(o)
            }
            if !self.walks.is_empty() && !self.s.paused() {
                self.step();
                continue;
            }
            if self.fresh {
                self.settle()
            }
            self.follow();
            if self.s.dirty.load(Relaxed) && self.saved.elapsed().as_secs() >= 60 {
                self.store()
            }
            self.wait()
        }
        if self.s.dirty.load(Relaxed) && !self.s.roots().is_empty() {
            self.store()
        }
    }
    fn store(&mut self) {
        self.s.save(&self.tree);
        self.saved = Instant::now()
    }
    fn restore(&mut self, fresh: bool) {
        let had = self.s.dir.join(LIST).exists();
        let loaded = self.s.load();
        let notice = if had && loaded.is_none() {
            if fresh {
                "저장된 목록을 열 수 없어서 새로 만들고 있어요."
            } else {
                "저장된 목록이 깨져서 버리고 새로 만들고 있어요."
            }
        } else {
            ""
        };
        let (mut roots, mut round) = (self.s.roots(), 0);
        if let Some((r, tree, text)) = loaded {
            (self.tree, round) = (tree, text);
            if roots.is_empty() {
                roots = r
            }
        } else if had {
            self.s.forget_files()
        }
        let end = self
            .s
            .open_text(round, self.tree.0.is_empty())
            .unwrap_or_default();
        // 글자 파일이 짧아졌으면 그 문서만 다시 읽는다.
        let torn = self.tree.0.iter().flat_map(|f| &f.rows).any(|r| {
            r.body
                .get()
                .is_some_and(|b| b.len > 0 && b.at + b.len as u64 > end)
        });
        if torn {
            let _ = self.s.tidy_text(&mut self.tree);
        }
        for e in fs::read_dir(&self.s.dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let now = self.s.text.read().unwrap().as_ref().map(|t| t.round);
            if n.ends_with(".new")
                || n.starts_with("text-") && now.is_some_and(|r| n != text_name(r))
            {
                let _ = fs::remove_file(e.path());
            }
        }
        {
            let mut mine = self.s.roots.lock().unwrap();
            if mine.is_empty() {
                *mine = roots
            }
        }
        {
            let mut st = self.s.status.lock().unwrap();
            st.loading = false;
            st.notice = notice.into();
        }
        self.s.publish(&self.tree);
        self.s.dirty.store(false, Relaxed);
        self.begin()
    }
    fn begin(&mut self) {
        let roots = self.s.roots();
        let tops = tops(&roots);
        self.watches.retain(|w| tops.contains(&w.root));
        self.walks.clear();
        self.skipped = Skipped::default();
        let before = self.tree.0.len();
        self.tree
            .0
            .retain(|f| tops.iter().any(|t| f.path.starts_with(t)));
        if before != self.tree.0.len() {
            // 사용자가 뺀 폴더의 이름과 글자를 저장소에도 남기지 않는다.
            self.s.publish(&self.tree);
            let _ = self.s.tidy_text(&mut self.tree);
            self.store()
        }
        for t in tops {
            // 먼저 알림을 켜고 훑어야 그사이에 바뀐 것을 놓치지 않는다.
            if !self.watches.iter().any(|w| w.root == t)
                && self.watches.len() < 60
                && let Some(w) = Watch::new(&t)
            {
                self.watches.push(w)
            }
            self.walks.push(Walk {
                stack: vec![t.clone()],
                root: t,
                seen: Some(HashSet::new()),
            })
        }
        self.fresh = !self.walks.is_empty();
        self.s.walking.store(self.fresh, Relaxed);
        self.s.status.lock().unwrap().walking = !self.walks.is_empty();
        self.s.tell()
    }
    fn obey(&mut self, o: Order) {
        match o {
            Order::Roots | Order::Again => self.begin(),
            Order::Clear => {
                self.walks.clear();
                self.watches.clear();
                self.touched.clear();
                self.tree = List::default();
                self.s.forget_files();
                let _ = self.s.open_text(0, true);
                self.s.publish(&self.tree);
                self.s.dirty.store(false, Relaxed);
                *self.s.status.lock().unwrap() = Status::default();
                self.s.tell()
            }
        }
    }
    /// 이름 읽기가 끝난 뒤 한 번.
    fn settle(&mut self) {
        self.fresh = false;
        self.s.walking.store(false, Relaxed);
        {
            let mut st = self.s.status.lock().unwrap();
            st.walking = false;
            st.links = self.skipped.links;
            st.denied = self.skipped.denied;
        }
        self.s.publish(&self.tree);
        let dead = {
            let end = self.s.text.read().unwrap().as_ref().map_or(0, |t| t.end);
            let live = self
                .tree
                .0
                .iter()
                .flat_map(|f| &f.rows)
                .filter_map(|r| r.body.get())
                .map(|b| b.len as u64)
                .sum::<u64>();
            end.saturating_sub(live) > live.max(16 << 20)
        };
        if dead {
            let _ = self.s.tidy_text(&mut self.tree);
        }
        self.store()
    }
    fn step(&mut self) {
        let start = Instant::now();
        while start.elapsed().as_millis() < 40 {
            let Some(w) = self.walks.last_mut() else {
                break;
            };
            let Some(dir) = w.stack.pop() else {
                let w = self.walks.pop().unwrap();
                if let Some(seen) = w.seen
                    && !seen.is_empty()
                {
                    self.tree
                        .0
                        .retain(|f| !f.path.starts_with(&w.root) || seen.contains(&f.path));
                }
                continue;
            };
            match list(&dir, &mut self.skipped) {
                Ok((f, below)) => {
                    if let Some(seen) = &mut w.seen {
                        seen.insert(dir.clone());
                        w.stack.extend(below)
                    } else {
                        let tree = &self.tree;
                        w.stack
                            .extend(below.into_iter().filter(|p| tree.get(p).is_none()))
                    }
                    self.tree.put(f);
                }
                Err(e) => {
                    let gone = dir == w.root && w.seen.is_some();
                    if gone {
                        // 뽑힌 드라이브의 지난 목록은 남기고 연결되지 않았다고 말한다.
                        w.seen = Some(HashSet::new());
                        let mut st = self.s.status.lock().unwrap();
                        if !st.offline.contains(&dir) {
                            st.offline.push(dir)
                        }
                    } else if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                        self.skipped.denied += 1
                    }
                    continue;
                }
            }
            let mut st = self.s.status.lock().unwrap();
            if !st.offline.is_empty() {
                st.offline.retain(|p| *p != dir)
            }
        }
        if self.shown.elapsed().as_millis() > 300 {
            self.s.publish(&self.tree);
            self.shown = Instant::now()
        }
    }
    /// 알림으로 받은 폴더만 다시 읽는다. 한창 바뀌는 동안에는 잠깐 모았다가 한다.
    fn follow(&mut self) {
        let mut lost = vec![];
        for w in &mut self.watches {
            if w.live && w.ready() {
                let before = self.touched.len();
                if !w.collect(&mut self.touched) {
                    lost.push(w.root.clone())
                }
                if before != self.touched.len() || !lost.is_empty() {
                    self.first_touch.get_or_insert_with(Instant::now);
                    self.last_touch = Instant::now()
                }
            }
        }
        let dead = self.watches.iter().any(|w| !w.live);
        self.watches.retain(|w| w.live);
        if dead || !lost.is_empty() {
            self.touched.clear();
            self.first_touch = None;
            self.begin();
            return;
        }
        let Some(first) = self.first_touch else {
            return;
        };
        if self.last_touch.elapsed().as_millis() < 250 && first.elapsed().as_millis() < 1500 {
            return;
        }
        self.first_touch = None;
        let mut changed = false;
        for dir in std::mem::take(&mut self.touched) {
            let Some(root) = self
                .watches
                .iter()
                .map(|w| &w.root)
                .find(|r| dir.starts_with(r))
                .cloned()
            else {
                continue;
            };
            if hidden_below(&root, &dir) {
                continue;
            }
            match list(&dir, &mut Skipped::default()) {
                Ok((f, below)) => {
                    let gone = self.tree.get(&dir).map_or(vec![], |old| {
                        old.rows
                            .iter()
                            .filter(|r| r.kind == Kind::Folder)
                            .map(|r| old.file(r))
                            .filter(|p| !below.contains(p))
                            .collect::<Vec<_>>()
                    });
                    changed |= self.tree.put(f);
                    for p in gone {
                        changed |= self.tree.drop_tree(&p)
                    }
                    let new = below
                        .into_iter()
                        .filter(|p| self.tree.get(p).is_none())
                        .collect::<Vec<_>>();
                    if !new.is_empty() {
                        changed = true;
                        self.walks.push(Walk {
                            root,
                            stack: new,
                            seen: None,
                        })
                    }
                }
                Err(_) if dir != root => changed |= self.tree.drop_tree(&dir),
                Err(_) => (),
            }
        }
        if changed {
            self.s.publish(&self.tree);
            self.shown = Instant::now()
        }
    }
    fn wait(&self) {
        let mut events = vec![self.s.wake.0];
        events.extend(self.watches.iter().map(|w| w.event.0));
        let time = if self.first_touch.is_some() {
            100
        } else if self.s.dirty.load(Relaxed) {
            5000
        } else {
            60_000
        };
        unsafe {
            WaitForMultipleObjects(events.len() as _, events.as_ptr(), 0, time);
        }
    }
}

/// 남이 바꿔치기한 링크를 따라가지 않도록 연 다음에 실제 위치와 크기, 시각을 확인한다.
pub fn open_checked(path: &Path, size: u64, modified: i64) -> Option<File> {
    let wanted = long(path);
    let f = OpenOptions::new()
        .access_mode(GENERIC_READ)
        .share_mode(7)
        .custom_flags(
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_SEQUENTIAL_SCAN,
        )
        .open(&wanted)
        .ok()?;
    let m = scan::meta(&f).ok()?;
    if m.attrs & FILE_ATTRIBUTE_DIRECTORY != 0 || m.size != size || m.modified != modified {
        return None;
    }
    let mut buf = vec![0u16; 32768];
    let n = unsafe {
        GetFinalPathNameByHandleW(f.as_raw_handle(), buf.as_mut_ptr(), buf.len() as _, 0)
    } as usize;
    let real = std::ffi::OsString::from_wide(buf.get(..n)?);
    let low = |s: &std::ffi::OsStr| s.to_string_lossy().to_lowercase();
    (low(&real) == low(wanted.as_os_str())).then_some(f)
}

struct Load(u64, u64, Instant);
impl Load {
    fn busy(&mut self) -> bool {
        if self.2.elapsed().as_millis() < 900 {
            return false;
        }
        let (mut i, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        unsafe { GetSystemTimes(&mut i, &mut k, &mut u) };
        let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        let (idle, all) = (n(i), n(k) + n(u));
        let (a, b) = (idle - self.0, all - self.1);
        let first = self.1 == 0;
        *self = Self(idle, all, Instant::now());
        !first && b > 0 && a * 100 / b < 15
    }
}

fn battery() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 0 }
}

fn read_bodies(s: &Arc<Shared>) {
    unsafe {
        // 켜진 프로그램을 방해하지 않도록 디스크와 메모리도 낮은 순위로 쓴다.
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
    let mut queue: Vec<(bool, i64, Arc<Folder>, usize)> = vec![];
    let mut seen = 0;
    let mut failed = HashSet::<(PathBuf, i64)>::new();
    let mut load = Load(0, 0, Instant::now());
    let mut told = Instant::now();
    let stop = || s.stop.load(Relaxed);
    let rest = |why: &'static str| {
        let mut st = s.status.lock().unwrap();
        if st.rest != why {
            st.rest = why;
            drop(st);
            s.tell()
        }
    };
    while !stop() {
        if s.version() != seen || queue.is_empty() && s.version() != seen {
            seen = s.version();
            let (list, roots, pictures) = (s.list(), s.roots(), s.pictures.load(Relaxed));
            queue.clear();
            for f in &list.0 {
                if !reads(&roots, &f.path) {
                    continue;
                }
                for (i, r) in f.rows.iter().enumerate() {
                    if r.body.get().is_none() && r.flags & CLOUD == 0 && wanted(f, r, pictures) {
                        queue.push((r.kind != Kind::Picture, r.modified, f.clone(), i))
                    }
                }
            }
            queue.sort_by_key(|a| (a.0, a.1))
        }
        if s.paused() {
            rest("잠깐 멈췄어요");
            thread::sleep(Duration::from_millis(200));
            continue;
        }
        if s.walking.load(Relaxed) || queue.is_empty() {
            rest("");
            thread::park_timeout(Duration::from_millis(if s.walking.load(Relaxed) {
                50
            } else {
                400
            }));
            continue;
        }
        if !s.eager {
            if battery() {
                rest("배터리로 쓰는 중이라 쉬고 있어요");
                thread::sleep(Duration::from_secs(2));
                continue;
            }
            if load.busy() {
                rest("PC가 바빠서 천천히 읽고 있어요");
                thread::sleep(Duration::from_secs(1))
            } else {
                rest("")
            }
        }
        let (_, _, f, i) = queue.pop().unwrap();
        let r = &f.rows[i];
        let path = f.file(r);
        if r.body.get().is_some() || failed.contains(&(path.clone(), r.modified)) {
            continue;
        }
        let Some(body) = read_one(s, &path, &f.ext(r), r, &stop) else {
            // 다른 프로그램이 잡고 있거나 그사이 바뀐 파일은 다음에 켤 때 다시 본다.
            failed.insert((path, r.modified));
            continue;
        };
        let _ = r.body.set(Arc::new(body));
        s.dirty.store(true, Relaxed);
        if told.elapsed().as_millis() > 700 || queue.is_empty() {
            s.count();
            s.tell();
            told = Instant::now()
        }
    }
}

fn read_one(s: &Shared, path: &Path, ext: &str, r: &Row, stop: &dyn Fn() -> bool) -> Option<Body> {
    if scan::secret(path) {
        return Some(Body::none(State::Secret));
    }
    let f = open_checked(path, r.size, r.modified)?;
    let (state, words) = if r.kind == Kind::Picture {
        crate::ocr::picture(f, ext, stop)?
    } else {
        let first = text::ask(f, ext, stop)?;
        if first.0 == State::Image && ext == "pdf" && s.pictures.load(Relaxed) {
            crate::ocr::pages(open_checked(path, r.size, r.modified)?, stop)?
        } else {
            first
        }
    };
    if words.is_empty() {
        return Some(Body::none(state));
    }
    let lines = words
        .lines()
        .filter(|l| !l.starts_with(text::PLACE))
        .map(compact)
        .collect::<Vec<_>>();
    let (id, at, len) = s.keep(&words).ok()?;
    Some(Body {
        state,
        id,
        at,
        len,
        marks: marks(&lines),
    })
}

/// 사용자가 고른 폴더를 실제 위치로 바꾼다. 링크, 네트워크, 시스템 폴더는 받지 않는다.
pub fn accept(p: &Path) -> Result<PathBuf, &'static str> {
    let p = scan::local(p).map_err(|_| "이 PC에 있는 폴더만 고를 수 있어요.")?;
    scan::check_dirs(&p).map_err(|_| "바로 가기나 연결된 폴더 말고 실제 폴더를 골라 주세요.")?;
    let p = fs::canonicalize(&p).map_err(|_| "폴더를 열 수 없어요.")?;
    let p = plain(&p);
    let mut at = PathBuf::new();
    for c in p.iter() {
        if at.has_root() && closed(&at, &c.to_string_lossy()) {
            return Err("Windows나 프로그램이 쓰는 폴더는 찾지 않아요.");
        }
        at.push(c)
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn until(what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed().as_secs() < 20, "{what}");
            thread::sleep(Duration::from_millis(10));
        }
    }
    fn has(e: &Engine, p: &Path) -> bool {
        e.shared.list().lookup(p).is_some()
    }
    fn setup() -> (PathBuf, PathBuf, Vec<Root>) {
        let base = plain(&crate::check::sandbox());
        let (root, dir) = (base.join("찾을 곳"), base.join("저장"));
        fs::create_dir_all(root.join("수업")).unwrap();
        fs::write(root.join("수업/도커.txt"), "컨테이너를 배운다").unwrap();
        let roots = vec![Root {
            path: root.clone(),
            body: false,
        }];
        (root, dir, roots)
    }
    #[test]
    fn remembers_then_follows_changes() {
        let (root, dir, roots) = setup();
        let mut e = Engine::start(&dir, 0, true).unwrap();
        e.set_roots(roots.clone());
        let f = root.join("수업/도커.txt");
        until("첫 목록", || has(&e, &f) && !e.shared.status().walking);
        // 켜져 있는 동안 바뀐 것.
        fs::create_dir(root.join("새 폴더")).unwrap();
        fs::write(root.join("새 폴더/안.txt"), "1").unwrap();
        until("새 폴더", || has(&e, &root.join("새 폴더/안.txt")));
        fs::rename(root.join("새 폴더"), root.join("옮김")).unwrap();
        until("이름 바꾸기", || {
            has(&e, &root.join("옮김/안.txt")) && !has(&e, &root.join("새 폴더/안.txt"))
        });
        fs::remove_dir_all(root.join("옮김")).unwrap();
        until("지우기", || !has(&e, &root.join("옮김/안.txt")));
        e.stop();
        drop(e);
        // 꺼져 있는 동안 바뀐 것.
        fs::write(root.join("꺼진 동안.txt"), "2").unwrap();
        fs::remove_file(&f).unwrap();
        let e = Engine::start(&dir, 0, true).unwrap();
        until("지난 목록", || !e.shared.status().loading);
        assert_eq!(e.shared.roots(), roots);
        until("다시 확인", || {
            has(&e, &root.join("꺼진 동안.txt")) && !has(&e, &f)
        });
        e.clear();
        until("지우기", || e.shared.list().len() == 0);
        assert!(!dir.join(LIST).exists());
        assert!(e.shared.roots().is_empty());
    }
    #[test]
    fn broken_list_is_dropped_and_said() {
        let (root, dir, roots) = setup();
        let mut e = Engine::start(&dir, 0, true).unwrap();
        e.set_roots(roots.clone());
        until("첫 목록", || !e.shared.status().walking);
        e.stop();
        let mut raw = fs::read(dir.join(LIST)).unwrap();
        let n = raw.len() / 2;
        raw[n] ^= 1;
        fs::write(dir.join(LIST), raw).unwrap();
        let e = Engine::start(&dir, 0, true).unwrap();
        until("읽기", || !e.shared.status().loading);
        assert!(e.shared.status().notice.contains("깨져서"));
        e.set_roots(roots);
        until("새 목록", || has(&e, &root.join("수업/도커.txt")));
    }
    #[test]
    fn text_survives_repacking() {
        let (root, dir, roots) = setup();
        let mut e = Engine::start(&dir, 0, true).unwrap();
        e.set_roots(roots);
        until("첫 목록", || !e.shared.status().walking);
        let s = &e.shared;
        s.keep("버릴 글").unwrap();
        let (id, at, len) = s.keep("도커를 배우는 시간").unwrap();
        let f = root.join("수업/도커.txt");
        {
            let list = s.list();
            let (_, r) = list.lookup(&f).unwrap();
            r.body
                .set(Arc::new(Body {
                    state: State::Read,
                    id,
                    at,
                    len,
                    marks: marks(&[]),
                }))
                .ok()
                .unwrap();
        }
        let mut tree = (*s.list()).clone();
        s.tidy_text(&mut tree).unwrap();
        let (_, r) = tree.lookup(&f).unwrap();
        let b = r.body.get().unwrap();
        assert_eq!(
            (b.at, s.text(b).unwrap().as_str()),
            (0, "도커를 배우는 시간")
        );
        let other = Body {
            id: b.id ^ 1,
            marks: marks(&[]),
            ..Body::none(State::Read)
        };
        assert!(
            s.text(&Body {
                at: 0,
                len: b.len,
                ..other
            })
            .is_none()
        );
        e.stop()
    }
    #[test]
    fn swapped_junction_is_not_followed() {
        let (root, _, _) = setup();
        let f = root.join("수업").join("도커.txt");
        let m = scan::meta(&File::open(&f).unwrap()).unwrap();
        assert!(open_checked(&f, m.size, m.modified).is_some());
        assert!(open_checked(&f, m.size + 1, m.modified).is_none());
        fs::rename(root.join("수업"), root.join("진짜")).unwrap();
        let ok = std::process::Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(root.join("수업"))
            .arg(root.join("진짜"))
            .output()
            .unwrap();
        assert!(ok.status.success());
        assert!(open_checked(&f, m.size, m.modified).is_none());
        let (rows, below) = list(&root, &mut Skipped::default()).unwrap();
        assert_eq!((rows.rows.len(), below.len()), (1, 1));
        fs::remove_dir(root.join("수업")).unwrap();
    }
    #[test]
    fn system_places_are_not_accepted() {
        for p in [
            r"C:\Windows",
            r"C:\Program Files",
            r"\\server\share",
            "상대",
        ] {
            assert!(accept(Path::new(p)).is_err(), "{p}");
        }
        let (root, _, _) = setup();
        assert_eq!(accept(&root).unwrap(), root);
    }
}
