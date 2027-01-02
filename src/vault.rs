//! 치우기의 실행과 되돌리기. 기록을 먼저 쓰고, 확인한 파일만 같은 드라이브 안에서 자리를 옮긴다.
//! 덮어쓰지 않고, 스스로 지우지 않고, 다른 드라이브로 복사하지 않는다.
use crate::{digest::*, list::long, plan::ntfs, scan::*, seal::Seal, space::compare};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, *},
        Storage::FileSystem::*,
        System::Registry::*,
        UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW},
    },
    core::w,
};

/// 옮기지 않은 이유. 사용자에게 그대로 말한다.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Why {
    Open,
    Changed,
    Gone,
    Taken,
    Keep,
    Last,
    Links,
    Streams,
    ReadOnly,
    Special,
    Cloud,
    Secret,
    Live,
    Folder,
    Denied,
    Drive,
    Name,
    Page,
    Bin,
    Failed,
    Stopped,
}
impl Why {
    pub fn text(self) -> &'static str {
        match self {
            Self::Open => "다른 프로그램이 열어 두었어요",
            Self::Changed => "그사이 파일이 바뀌어서 멈췄어요",
            Self::Gone => "그사이 없어졌거나 다른 곳으로 옮겨졌어요",
            Self::Taken => "옮길 자리에 같은 이름이 있어요",
            Self::Keep => "남길 파일이 바뀌었거나 없어졌어요",
            Self::Last => "남긴 파일이 없어져서 이것이 마지막 하나예요",
            Self::Links => "다른 이름으로도 이어진 파일이에요",
            Self::Streams => "숨은 추가 내용이 붙어 있어요",
            Self::ReadOnly => "읽기 전용이에요",
            Self::Special => "특별한 속성이 있어요",
            Self::Cloud => "아직 PC에 내려받지 않았어요",
            Self::Secret => "비밀번호나 열쇠일 수 있어요",
            Self::Live => "가상 PC, 데이터베이스, 메일이 쓰는 파일이에요",
            Self::Folder => "폴더가 바뀌었거나 연결된 폴더예요",
            Self::Denied => "권한이 없어요",
            Self::Drive => "이 드라이브에서는 정확히 되돌릴 수 없어요",
            Self::Name => "이름에 깨진 글자가 있어요",
            Self::Page => "함께 저장된 폴더와 이어진 웹 페이지예요",
            Self::Bin => "휴지통에 들어가지 않아서 그대로 두었어요",
            Self::Failed => "Windows가 옮기지 못했어요",
            Self::Stopped => "멈춰서 옮기지 않았어요",
        }
    }
    fn from(e: &io::Error) -> Self {
        match e.raw_os_error().map(|n| n as u32) {
            Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => Self::Open,
            Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => Self::Gone,
            Some(ERROR_ACCESS_DENIED) => Self::Denied,
            Some(ERROR_ALREADY_EXISTS | ERROR_FILE_EXISTS) => Self::Taken,
            _ => Self::Failed,
        }
    }
}
type Res<T> = Result<T, Why>;

/// 같은 파일인지 알아보는 값.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Mark {
    pub id: Id,
    pub size: u64,
    pub modified: i64,
    pub created: i64,
    pub changed: i64,
}
impl Mark {
    pub fn of(m: &Meta) -> Self {
        Self {
            id: m.id,
            size: m.size,
            modified: m.modified,
            created: m.created,
            changed: m.changed,
        }
    }
    fn like(&self, o: &Self) -> bool {
        (self.id, self.size, self.modified, self.created) == (o.id, o.size, o.modified, o.created)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
    pub mark: Mark,
    /// 남길 파일이 없을 때 내용이 그대로인지 보는 값.
    pub print: Digest,
    pub keep: Option<(PathBuf, Mark)>,
    /// 무엇을 왜 남기는지. 화면에 보인다.
    pub note: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    /// 0 똑같은 파일, 1 종류별로 나누기, 2 설치 파일.
    pub card: u8,
    pub dir: PathBuf,
    pub at: i64,
    /// 이번에 쓸 보관함 안의 폴더. 종류별로 나누기에는 없다.
    pub room: Option<PathBuf>,
    pub moves: Vec<Move>,
}

#[derive(Serialize, Deserialize)]
enum Note {
    Plan(Plan),
    Made(PathBuf),
    Try(u32),
    Done(u32),
    Skip(u32, Why),
    End,
    Back,
    Undone(u32),
    Stay(u32, Why),
    BackEnd,
    Binned(u32),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Wait,
    Moved,
    Skip(Why),
    Back,
    Binned,
    /// 사용자가 그 뒤 직접 옮기거나 지웠다. 기록에는 쓰지 않는다.
    Away,
}

/// 정리 한 번의 기록 전체.
#[derive(Clone)]
pub struct Job {
    pub stamp: u64,
    pub plan: Plan,
    pub steps: Vec<Step>,
    /// 되돌리지 못한 이유.
    pub stays: BTreeMap<u32, Why>,
    /// 그 드라이브가 지금 연결되어 있지 않다.
    pub off: bool,
    made: Vec<PathBuf>,
    ended: bool,
    back: bool,
    seq: u64,
    len: u64,
}
impl Job {
    pub fn count(&self, f: impl Fn(Step) -> bool) -> usize {
        self.steps.iter().filter(|s| f(**s)).count()
    }
    pub fn moved(&self) -> usize {
        self.count(|s| s == Step::Moved)
    }
    pub fn bytes(&self) -> u64 {
        self.steps
            .iter()
            .zip(&self.plan.moves)
            .filter(|(s, _)| **s == Step::Moved)
            .map(|(_, m)| m.mark.size)
            .sum()
    }
    /// 지난번에 끝까지 하지 못했는지.
    pub fn stuck(&self) -> bool {
        !self.ended || self.back
    }
    /// 되돌리다가 멈췄는지.
    pub fn backward(&self) -> bool {
        self.back
    }
    fn take(&mut self, n: Note) {
        let set = |s: &mut Vec<Step>, i: u32, v| {
            if let Some(x) = s.get_mut(i as usize) {
                *x = v
            }
        };
        match n {
            Note::Plan(_) | Note::Try(_) => (),
            Note::Made(p) => self.made.push(p),
            Note::Done(i) => set(&mut self.steps, i, Step::Moved),
            Note::Skip(i, w) => set(&mut self.steps, i, Step::Skip(w)),
            Note::End => self.ended = true,
            Note::Back => {
                self.ended = true;
                self.back = true;
                self.stays.clear()
            }
            Note::Undone(i) => set(&mut self.steps, i, Step::Back),
            Note::Stay(i, w) => {
                self.stays.insert(i, w);
            }
            Note::BackEnd => self.back = false,
            Note::Binned(i) => set(&mut self.steps, i, Step::Binned),
        }
    }
    /// 기록보다 실제 자리를 믿는다. 옮긴 직후 꺼졌으면 기록이 한 줄 늦을 수 있다.
    fn settle(&mut self) {
        self.off = !self.plan.ready();
        for n in self.late() {
            self.take(n)
        }
        if !self.off {
            for (s, m) in self.steps.iter_mut().zip(&self.plan.moves) {
                if *s == Step::Moved && gone(&m.to, m.mark.id) {
                    *s = Step::Away
                }
            }
        }
    }
    /// 실제로는 끝났는데 아직 적지 못한 줄. 휴지통에서 보관함으로 복원한 것도 여기서 알아본다.
    fn late(&self) -> Vec<Note> {
        if self.off {
            return vec![];
        }
        let both = self.steps.iter().zip(&self.plan.moves).enumerate();
        both.filter_map(|(i, (s, m))| match s {
            Step::Wait | Step::Skip(_) | Step::Binned if at(&m.to, m.mark.id) => {
                Some(Note::Done(i as _))
            }
            Step::Moved if self.back && at(&m.from, m.mark.id) => Some(Note::Undone(i as _)),
            _ => None,
        })
        .collect()
    }
}
impl Plan {
    /// 정리한 바로 그 드라이브가 연결되어 있는지. 아니면 아무것도 단정하지 않는다.
    fn ready(&self) -> bool {
        self.moves.iter().take(1).all(|m| {
            [&m.from, &m.to].iter().all(|p| {
                p.ancestors()
                    .last()
                    .and_then(|top| open(&long(top), false).ok())
                    .and_then(|f| info_id(&f).ok())
                    .is_some_and(|n| n.0 == m.mark.id.0)
            })
        })
    }
}
const TAIL: &str = "dat";
fn file(dir: &Path, stamp: u64) -> PathBuf {
    dir.join(format!("{stamp:020}.{TAIL}"))
}
fn name(stamp: u64, seq: u64) -> Vec<u8> {
    format!("tidy:{stamp}:{seq}").into_bytes()
}
/// 줄마다 잠그고 차례를 함께 묶는다. 줄을 빼거나 바꾸면 거기서부터 읽지 않는다.
fn read(dir: &Path, seal: &Seal, stamp: u64) -> io::Result<Option<Job>> {
    let mut f = io::BufReader::new(File::open(file(dir, stamp))?);
    let all = f.get_ref().metadata()?.len();
    let mut job: Option<Job> = None;
    let (mut seq, mut len) = (0, 0);
    loop {
        let mut n = [0; 4];
        if f.read_exact(&mut n).is_err() {
            break;
        }
        let n = u32::from_le_bytes(n) as u64;
        if len + 4 + n > all {
            break;
        }
        let mut b = vec![0; n as usize];
        f.read_exact(&mut b)?;
        let Some(note) = seal
            .unlock(&name(stamp, seq), b)
            .ok()
            .and_then(|b| serde_json::from_slice::<Note>(&b).ok())
        else {
            break;
        };
        seq += 1;
        len += 4 + n;
        match (&mut job, note) {
            (None, Note::Plan(plan)) => {
                job = Some(Job {
                    stamp,
                    steps: vec![Step::Wait; plan.moves.len()],
                    plan,
                    stays: BTreeMap::new(),
                    off: false,
                    made: vec![],
                    ended: false,
                    back: false,
                    seq: 0,
                    len: 0,
                })
            }
            (None, _) => break,
            (Some(j), n) => j.take(n),
        }
    }
    Ok(job.map(|mut j| {
        (j.seq, j.len) = (seq, len);
        j
    }))
}
/// 지난 정리를 새것부터. 읽지 못한 기록의 수도 알린다.
pub fn past(dir: &Path, seal: &Seal) -> (Vec<Job>, usize) {
    let mut stamps = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let p = e.ok()?.path();
            (p.extension()? == TAIL).then(|| p.file_stem()?.to_str()?.parse().ok())?
        })
        .collect::<Vec<u64>>();
    stamps.sort_by(|a, b| b.cmp(a));
    let mut bad = 0;
    let jobs = stamps
        .into_iter()
        .filter_map(|s| match read(dir, seal, s) {
            Ok(Some(mut j)) => {
                j.settle();
                Some(j)
            }
            _ => {
                bad += 1;
                None
            }
        })
        .collect();
    (jobs, bad)
}

struct Log<'a> {
    f: File,
    seal: &'a Seal,
    stamp: u64,
    seq: u64,
}
impl Log<'_> {
    fn add(&mut self, n: &Note) -> io::Result<()> {
        let raw = serde_json::to_vec(n)?;
        let b = self.seal.lock(&name(self.stamp, self.seq), &raw)?;
        let mut line = (b.len() as u32).to_le_bytes().to_vec();
        line.extend(b);
        self.f.write_all(&line)?;
        self.seq += 1;
        Ok(())
    }
}

/// 내용이 그대로인지 보는 값. 큰 파일은 처음, 가운데, 끝과 크기를 본다.
pub fn print(f: &mut File, size: u64) -> io::Result<Digest> {
    const PIECE: u64 = 64 << 10;
    let c = Control::default();
    if size <= 4 << 20 {
        f.rewind()?;
        return hash(f, &c);
    }
    let mut all = size.to_le_bytes().to_vec();
    for at in [0, size / 2, size - PIECE] {
        f.seek(SeekFrom::Start(at))?;
        Read::take(&mut *f, PIECE).read_to_end(&mut all)?;
    }
    hash(&mut &all[..], &c)
}

/// 인터넷에서 받았다는 Windows의 표시만 함께 옮긴다. 다른 추가 내용이 있으면 건드리지 않는다.
fn streams(f: &File) -> bool {
    let mut b = [0u64; 1024];
    let ok = unsafe {
        GetFileInformationByHandleEx(
            f.as_raw_handle(),
            FileStreamInfo,
            b.as_mut_ptr().cast(),
            8192,
        )
    };
    if ok == 0 {
        return false;
    }
    let raw = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), 8192) };
    let mut at = 0usize;
    loop {
        let Some(h) = raw.get(at..at + 24) else {
            return false;
        };
        let n = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap()) as usize;
        let Some(text) = raw.get(at + 24..at + 24 + n(4)) else {
            return false;
        };
        let s = String::from_utf16_lossy(
            &text
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect::<Vec<_>>(),
        );
        let small = u64::from_le_bytes(h[8..16].try_into().unwrap()) <= 4096;
        if s != "::$DATA" && !(s == ":Zone.Identifier:$DATA" && small) {
            return false;
        }
        if n(0) == 0 {
            return true;
        }
        at += n(0)
    }
}

/// 옮겨도 되는 파일인지. 내용은 읽지 않는다.
pub fn fit(f: &File) -> Res<Meta> {
    let m = meta(f).map_err(|_| {
        let a = f.metadata().map_or(0, |m| {
            std::os::windows::fs::MetadataExt::file_attributes(&m)
        });
        if a & ONLINE != 0 {
            Why::Cloud
        } else {
            Why::Special
        }
    })?;
    const FINE: u32 = FILE_ATTRIBUTE_NORMAL
        | FILE_ATTRIBUTE_ARCHIVE
        | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED
        | FILE_ATTRIBUTE_COMPRESSED
        | FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_PINNED
        | FILE_ATTRIBUTE_UNPINNED;
    if m.attrs & FILE_ATTRIBUTE_READONLY != 0 {
        Err(Why::ReadOnly)
    } else if m.attrs & !FINE != 0 {
        Err(Why::Special)
    } else if m.links != 1 {
        Err(Why::Links)
    } else if !ntfs(f) {
        Err(Why::Drive)
    } else if !streams(f) {
        Err(Why::Streams)
    } else {
        Ok(m)
    }
}
/// 계획을 세울 때 여는 방법. 다른 프로그램이 쓰고 있으면 열리지 않는다.
pub fn look(p: &Path) -> Res<File> {
    open(&long(p), true).map_err(|e| Why::from(&e))
}
/// 옮길 파일을 잡는다. 놓을 때까지 아무도 쓰거나 지우지 못한다.
fn hold(p: &Path) -> Res<File> {
    let mut left = 3;
    loop {
        let r = OpenOptions::new()
            .access_mode(GENERIC_READ | DELETE)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
            .open(long(p));
        match r {
            Ok(f) => return Ok(f),
            // 백신이나 색인이 잠깐 잡은 것이면 곧 풀린다.
            Err(e) if Why::from(&e) == Why::Open && left > 0 => {
                left -= 1;
                std::thread::sleep(std::time::Duration::from_millis(60))
            }
            Err(e) => return Err(Why::from(&e)),
        }
    }
}
pub fn at(p: &Path, id: Id) -> bool {
    open(&long(p), false)
        .and_then(|f| info_id(&f))
        .is_ok_and(|n| n == id)
}
/// 그 자리에 없는 것이 확실할 때만 참이다. 열지 못한 것은 없는 것이 아니다.
fn gone(p: &Path, id: Id) -> bool {
    match open(&long(p), false) {
        Ok(f) => info_id(&f).is_ok_and(|n| n != id),
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}
/// 남기기로 한 파일이 아직 있는지. 이름이나 폴더가 바뀌었어도 파일 번호로 찾는다.
fn alive(keep: &Path, id: Id, near: &Path) -> bool {
    if fs::symlink_metadata(long(keep)).is_ok_and(|m| m.is_file()) {
        return true;
    }
    let Ok(side) = open(&long(near), false) else {
        return false;
    };
    let what = FILE_ID_DESCRIPTOR {
        dwSize: size_of::<FILE_ID_DESCRIPTOR>() as _,
        Type: ExtendedFileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 {
            ExtendedFileId: FILE_ID_128 { Identifier: id.1 },
        },
    };
    let h = unsafe {
        OpenFileById(
            side.as_raw_handle(),
            &what,
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            FILE_FLAG_OPEN_REPARSE_POINT,
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return false;
    }
    let f = unsafe { <File as std::os::windows::io::FromRawHandle>::from_raw_handle(h) };
    let mut b = vec![0u16; 32768];
    let n = unsafe { GetFinalPathNameByHandleW(f.as_raw_handle(), b.as_mut_ptr(), 32768, 0) };
    // 휴지통에 든 것은 남아 있는 것으로 치지 않는다.
    n > 0
        && n < 32768
        && !String::from_utf16_lossy(&b[..n as usize])
            .to_ascii_lowercase()
            .contains("\\$recycle.bin\\")
}
fn info_id(f: &File) -> io::Result<Id> {
    let mut a = FILE_ID_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            f.as_raw_handle(),
            FileIdInfo,
            (&raw mut a).cast(),
            size_of::<FILE_ID_INFO>() as _,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((a.VolumeSerialNumber, a.FileId.Identifier))
}
fn vacant(p: &Path) -> Res<()> {
    match fs::symlink_metadata(long(p)) {
        Ok(_) => Err(Why::Taken),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Why::from(&e)),
    }
}
fn rename(f: &File, to: &Path) -> Res<()> {
    // ReplaceIfExists는 0으로 둔다. 같은 이름이 생겼으면 Windows가 거절한다.
    let name = wide(long(to));
    let len = (name.len() - 1) * 2;
    let mut buf = vec![0u64; (size_of::<FILE_RENAME_INFO>() + len).div_ceil(8)];
    let raw = buf.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    let ok = unsafe {
        (*raw).FileNameLength = len as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            std::ptr::addr_of_mut!((*raw).FileName).cast::<u16>(),
            name.len(),
        );
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileRenameInfo,
            raw.cast(),
            (buf.len() * 8) as _,
        )
    };
    if ok == 0 {
        Err(Why::from(&io::Error::last_os_error()))
    } else {
        Ok(())
    }
}
/// 나와 관리자만 볼 수 있는 폴더. 드라이브 맨 위에 두어도 다른 사용자가 이름을 보지 못한다.
fn private(p: &Path) -> io::Result<()> {
    unsafe {
        let mut sd = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;OW)"),
            1,
            &mut sd,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as _,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let ok = CreateDirectoryW(wide(long(p)).as_ptr(), &sa);
        let e = io::Error::last_os_error();
        LocalFree(sd);
        if ok == 0 { Err(e) } else { Ok(()) }
    }
}

/// 폴더를 잡아 둔다. 일하는 동안 폴더를 링크로 바꿔치기할 수 없다.
#[derive(Default)]
struct Pins(HashMap<PathBuf, File>);
impl Pins {
    fn pin(&mut self, d: &Path) -> Res<()> {
        let d = long(d);
        if self.0.contains_key(&d) {
            return Ok(());
        }
        if let Some(up) = d.parent() {
            self.pin(up)?
        }
        let open = |access| {
            OpenOptions::new()
                .access_mode(access)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .open(&d)
        };
        let f = open(FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY)
            .or_else(|_| open(FILE_READ_ATTRIBUTES | FILE_TRAVERSE))
            .map_err(|e| match Why::from(&e) {
                Why::Denied => Why::Denied,
                _ => Why::Folder,
            })?;
        let a = f
            .metadata()
            .map(|m| std::os::windows::fs::MetadataExt::file_attributes(&m))
            .map_err(|_| Why::Folder)?;
        if a & FILE_ATTRIBUTE_DIRECTORY == 0 || meta(&f).is_err() {
            return Err(Why::Folder);
        }
        self.0.insert(d, f);
        Ok(())
    }
}

pub struct Work<'a> {
    log: Log<'a>,
    pub job: Job,
    pins: Pins,
    path: PathBuf,
}
pub type Tell<'a> = &'a mut dyn FnMut(usize, usize);
impl<'a> Work<'a> {
    /// 계획 전체를 디스크에 남긴 뒤에야 시작할 수 있다.
    pub fn new(dir: &Path, seal: &'a Seal, plan: Plan) -> io::Result<Self> {
        if !plan.ready() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        crate::seal::folder(dir)?;
        let mut stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros() as u64;
        let f = loop {
            match OpenOptions::new()
                .create_new(true)
                .write(true)
                .share_mode(FILE_SHARE_READ)
                .open(file(dir, stamp))
            {
                Ok(f) => break f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => stamp += 1,
                Err(e) => return Err(e),
            }
        };
        let mut log = Log {
            f,
            seal,
            stamp,
            seq: 0,
        };
        let wrote = log.add(&Note::Plan(plan)).and_then(|_| log.f.sync_all());
        drop(log);
        if let Err(e) = wrote {
            // 아직 아무것도 옮기지 않았다. 쓰다 만 기록은 남기지 않는다.
            let _ = fs::remove_file(file(dir, stamp));
            return Err(e);
        }
        Self::again(dir, seal, stamp)
    }
    /// 지난 기록에 이어서 쓴다.
    pub fn again(dir: &Path, seal: &'a Seal, stamp: u64) -> io::Result<Self> {
        let job = read(dir, seal, stamp)?.ok_or(io::ErrorKind::InvalidData)?;
        // 드라이브가 없을 때 이어서 하면 옮긴 것을 안 옮겼다고 적게 된다. 기록에 손대지 않는다.
        if !job.plan.ready() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let path = file(dir, stamp);
        let mut f = OpenOptions::new()
            .write(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)?;
        // 쓰다가 잘린 마지막 줄은 버린다.
        f.set_len(job.len)?;
        f.seek(SeekFrom::End(0))?;
        let log = Log {
            f,
            seal,
            stamp,
            seq: job.seq,
        };
        let mut w = Self {
            log,
            job,
            pins: Pins::default(),
            path,
        };
        // 늦은 줄을 먼저 적는다. 적지 않으면 일을 끝낸 뒤에 기록과 실제가 달라진다.
        for n in w.job.late() {
            w.note(n)?
        }
        Ok(w)
    }
    fn note(&mut self, n: Note) -> io::Result<()> {
        self.log.add(&n)?;
        self.job.take(n);
        Ok(())
    }
    /// 없는 폴더를 만든다. 만들었다는 기록이 먼저다.
    fn make(&mut self, d: &Path) -> io::Result<Res<()>> {
        if self.pins.0.contains_key(&long(d)) {
            return Ok(Ok(()));
        }
        if vacant(d).is_ok() {
            if let Some(up) = d.parent()
                && let Err(w) = self.make(up)?
            {
                return Ok(Err(w));
            }
            self.note(Note::Made(d.into()))?;
            let made = if d.file_name().is_some_and(|n| n == crate::list::VAULT) {
                private(d)
            } else {
                fs::create_dir(long(d))
            };
            if let Err(e) = made
                && e.kind() != io::ErrorKind::AlreadyExists
            {
                return Ok(Err(Why::from(&e)));
            }
        }
        Ok(self.pins.pin(d))
    }
    fn check(&mut self, m: &Move) -> Res<(File, Option<File>)> {
        self.pins.pin(m.from.parent().ok_or(Why::Folder)?)?;
        let mut f = hold(&m.from)?;
        let now = Mark::of(&fit(&f)?);
        if !now.like(&m.mark) {
            return Err(Why::Changed);
        }
        let keep = match &m.keep {
            Some((path, mark)) => {
                self.pins
                    .pin(path.parent().ok_or(Why::Keep)?)
                    .map_err(|_| Why::Keep)?;
                let mut k = look(path).map_err(|_| Why::Keep)?;
                let good = meta(&k).is_ok_and(|n| Mark::of(&n).like(mark)) && mark.id != now.id;
                if !good {
                    return Err(Why::Keep);
                }
                // 남길 파일을 잡은 채 처음부터 끝까지 다시 견준다.
                let same = compare(&mut f, &mut k, now.size, &Control::default());
                if !same.is_ok_and(|s| s) {
                    return Err(Why::Changed);
                }
                Some(k)
            }
            None => {
                let same = print(&mut f, now.size).is_ok_and(|p| p == m.print);
                if now.changed != m.mark.changed || !same {
                    return Err(Why::Changed);
                }
                None
            }
        };
        Ok((f, keep))
    }
    fn carry(&mut self, i: usize) -> io::Result<Res<()>> {
        let m = self.job.plan.moves[i].clone();
        // 남길 파일도 옮기기가 끝날 때까지 놓지 않는다.
        let (f, _keep) = match self.check(&m) {
            Ok(f) => f,
            Err(w) => return Ok(Err(w)),
        };
        let up = m.to.parent().unwrap_or(&m.to).to_owned();
        if let Err(w) = self.make(&up)? {
            return Ok(Err(w));
        }
        if let Err(w) = vacant(&m.to) {
            return Ok(Err(w));
        }
        self.note(Note::Try(i as _))?;
        Ok(rename(&f, &m.to))
    }
    /// 남은 것을 옮긴다. 멈추면 나머지는 옮기지 않은 것으로 적는다.
    pub fn run(&mut self, c: &Control, tell: Tell) -> io::Result<()> {
        let all = self.job.steps.len();
        for i in 0..all {
            if self.job.steps[i] == Step::Wait {
                let n = if !c.tick(0) {
                    Note::Skip(i as _, Why::Stopped)
                } else {
                    match self.carry(i)? {
                        Ok(()) => Note::Done(i as _),
                        Err(w) => Note::Skip(i as _, w),
                    }
                };
                self.note(n)?
            }
            tell(i + 1, all)
        }
        self.note(Note::End)?;
        self.pins.0.clear();
        self.sweep();
        self.log.f.sync_all()
    }
    fn restore(&mut self, i: usize) -> io::Result<Res<()>> {
        let m = self.job.plan.moves[i].clone();
        let (Some(a), Some(b)) = (m.to.parent(), m.from.parent()) else {
            return Ok(Err(Why::Folder));
        };
        if let Err(w) = self.pins.pin(a) {
            return Ok(Err(if vacant(&m.to).is_ok() { Why::Gone } else { w }));
        }
        let f = match hold(&m.to) {
            Ok(f) => f,
            Err(w) => return Ok(Err(w)),
        };
        if !info_id(&f).is_ok_and(|n| n == m.mark.id) {
            return Ok(Err(Why::Gone));
        }
        // 원래 폴더가 없어졌으면 다시 만든다.
        if let Err(w) = self.make(b)? {
            return Ok(Err(w));
        }
        Ok(vacant(&m.from).and_then(|_| rename(&f, &m.from)))
    }
    /// 옮긴 것을 모두 원래 자리로. 자리에 다른 파일이 있으면 그 파일만 남긴다.
    pub fn undo(&mut self, c: &Control, tell: Tell) -> io::Result<()> {
        self.note(Note::Back)?;
        self.log.f.sync_all()?;
        let all = self.job.steps.len();
        for i in (0..all).rev() {
            if matches!(self.job.steps[i], Step::Moved) {
                let n = if !c.tick(0) {
                    Note::Stay(i as _, Why::Stopped)
                } else {
                    match self.restore(i)? {
                        Ok(()) => Note::Undone(i as _),
                        Err(w) => Note::Stay(i as _, w),
                    }
                };
                self.note(n)?
            }
            tell(all - i, all)
        }
        // 시작하지 못하고 남아 있던 것은 옮기지 않은 것으로 끝낸다.
        for i in 0..all {
            if self.job.steps[i] == Step::Wait {
                self.note(Note::Skip(i as _, Why::Stopped))?
            }
        }
        self.note(Note::BackEnd)?;
        self.pins.0.clear();
        self.sweep();
        self.log.f.sync_all()
    }
    /// 보관함에 남은 이번 것을 휴지통으로 보낸다. 바로 지우지 않는다.
    pub fn empty(&mut self, c: &Control, tell: Tell) -> io::Result<BTreeMap<Why, usize>> {
        let mut left = BTreeMap::new();
        if self.job.plan.room.is_none() {
            return Ok(left);
        }
        let all = self.job.steps.len();
        for i in 0..all {
            if self.job.steps[i] == Step::Moved {
                let m = self.job.plan.moves[i].clone();
                let r = if !c.tick(0) {
                    Err(Why::Stopped)
                } else if !at(&m.to, m.mark.id) {
                    Err(Why::Gone)
                } else if m.keep.as_ref().is_some_and(|(k, n)| !alive(k, n.id, &m.to)) {
                    // 남긴 파일이 없어졌으면 보관함의 것이 마지막 하나다.
                    Err(Why::Last)
                } else {
                    self.pins
                        .pin(m.to.parent().unwrap_or(&m.to))
                        .and_then(|_| bin(&m.to))
                };
                match r {
                    Ok(()) => self.note(Note::Binned(i as _))?,
                    Err(w) => *left.entry(w).or_default() += 1,
                }
            }
            tell(i + 1, all)
        }
        self.pins.0.clear();
        self.sweep();
        self.log.f.sync_all()?;
        Ok(left)
    }
    /// 이번에 만든 폴더 가운데 빈 것만 없앤다. 내용이 있으면 Windows가 거절한다.
    fn sweep(&mut self) {
        let mut v = self.job.made.clone();
        v.sort_by_key(|p| std::cmp::Reverse(p.as_os_str().len()));
        // 링크는 안이 차 있어도 지워지므로 진짜 폴더일 때만 한다.
        let real = |d: &Path| open(&long(d), false).and_then(|f| meta(&f)).is_ok();
        for d in v.iter().filter(|d| real(d)) {
            let _ = fs::remove_dir(long(d));
        }
        // 보관함 자체는 여러 번 함께 쓰므로 비었을 때만 없앤다.
        if let Some(top) = self.job.plan.room.as_ref().and_then(|r| r.parent())
            && real(top)
        {
            let _ = fs::remove_dir(long(top));
        }
    }
    /// 아무것도 옮기지 않은 정리는 기록도 남기지 않는다.
    pub fn drop_if_nothing(self) {
        if self.job.ended
            && self.job.plan.ready()
            && self.job.late().is_empty()
            && self.job.count(|s| matches!(s, Step::Skip(_))) == self.job.steps.len()
        {
            let p = self.path.clone();
            drop(self);
            let _ = fs::remove_file(p);
        }
    }
}

unsafe extern "C" {
    fn fs_recycle(path: *const u16) -> i32;
}
fn number(root: HKEY, key: &str, n: *const u16) -> Option<u32> {
    let (mut v, mut size) = (0u32, 4);
    let r = unsafe {
        RegGetValueW(
            root,
            wide(key).as_ptr(),
            n,
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut v).cast(),
            &mut size,
        )
    };
    (r == 0).then_some(v)
}
/// 이 드라이브의 휴지통에 더 넣을 수 있는 크기. 꺼져 있거나 알 수 없으면 0이다.
/// Windows는 휴지통보다 큰 파일을 알리지 않고 완전히 지운다. 그래서 먼저 재 본다.
fn space(p: &Path) -> u64 {
    const BIN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\BitBucket";
    const RULE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer";
    let (mut top, mut id) = ([0u16; 512], [0u16; 64]);
    let guid = unsafe {
        if GetVolumePathNameW(wide(p).as_ptr(), top.as_mut_ptr(), 512) == 0
            || GetVolumeNameForVolumeMountPointW(top.as_ptr(), id.as_mut_ptr(), 64) == 0
        {
            return 0;
        }
        let s = String::from_utf16_lossy(&id);
        match (s.find('{'), s.find('}')) {
            (Some(a), Some(b)) => s[a..=b].to_string(),
            _ => return 0,
        }
    };
    let key = format!("{BIN}\\Volume\\{guid}");
    let off = |root, key: &str, n| number(root, key, n).is_some_and(|v| v != 0);
    if off(HKEY_CURRENT_USER, &key, w!("NukeOnDelete"))
        || off(HKEY_CURRENT_USER, BIN, w!("NukeOnDelete"))
        || [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .iter()
            .any(|r| off(*r, RULE, w!("NoRecycleFiles")))
    {
        return 0;
    }
    let (mut all, mut info) = (
        0,
        SHQUERYRBINFO {
            cbSize: size_of::<SHQUERYRBINFO>() as _,
            ..Default::default()
        },
    );
    unsafe {
        if GetDiskFreeSpaceExW(top.as_ptr(), null_mut(), &mut all, null_mut()) == 0
            || SHQueryRecycleBinW(top.as_ptr(), &mut info) < 0
        {
            return 0;
        }
    }
    // 한 번도 정하지 않았으면 Windows의 기본값(약 5%)보다 작게 본다.
    let mut max =
        number(HKEY_CURRENT_USER, &key, w!("MaxCapacity")).map_or(all / 25, |m| (m as u64) << 20);
    for r in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if let Some(n) = number(r, RULE, w!("RecycleBinSize")) {
            max = max.min(all / 100 * n.min(100) as u64)
        }
    }
    // 넘치면 휴지통에 먼저 있던 것이 지워진다. 그 전에 그만둔다.
    (max / 100 * 95).saturating_sub(info.i64Size.max(0) as u64)
}
/// 휴지통으로만 보낸다. 들어가지 않으면 하지 않는다.
pub fn bin(p: &Path) -> Res<()> {
    let p = crate::list::plain(p);
    let size = fs::symlink_metadata(&p).map_err(|e| Why::from(&e))?.len();
    if size >= space(&p) {
        return Err(Why::Bin);
    }
    match unsafe { fs_recycle(wide(&p).as_ptr()) } {
        1 if vacant(&p).is_ok() => Ok(()),
        2 => Err(Why::Bin),
        _ => Err(Why::Failed),
    }
}

#[cfg(test)]
#[path = "vault_tests.rs"]
mod tests;
