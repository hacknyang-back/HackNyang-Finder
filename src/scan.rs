//! 경로, 핸들 기반 메타데이터, 열거 및 변경 알림.

use crate::query::{decode, fold, initials};
use std::{
    collections::{BTreeMap, HashSet},
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime},
};
use windows_sys::Win32::{
    Foundation::*, Storage::FileSystem::*, System::Threading::WaitForSingleObject,
};

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn show(p: &Path) -> String {
    p.to_string_lossy().trim_start_matches(r"\\?\").to_owned()
}

pub fn local(p: &Path) -> io::Result<PathBuf> {
    let mut w = wide(p);
    if w.starts_with(&[92, 92, 63, 92]) {
        w.drain(..4);
    }
    if w.len() < 4
        || !matches!(w[0], 65..=90 | 97..=122)
        || w[1..3] != [58, 92]
        || w[3..].iter().any(|x| matches!(x, 58 | 47))
    {
        return Err(io::Error::other("로컬 폴더를 선택하세요"));
    }
    let drive = [w[0], 58, 92, 0];
    if !matches!(unsafe { GetDriveTypeW(drive.as_ptr()) }, 2 | 3) {
        return Err(io::Error::other("로컬 디스크만 지원합니다"));
    }
    w.pop();
    while w.len() > 3 && w.last() == Some(&92) {
        w.pop();
    }
    if w.split(|x| *x == 92).any(|x| x == [46] || x == [46, 46]) {
        return Err(io::Error::other("절대 경로가 필요합니다"));
    }
    let mut out = OsString::from(r"\\?\");
    out.push(OsString::from_wide(&w));
    Ok(out.into())
}

#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Debug,
    Default,
    Ord,
    PartialOrd,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum Role {
    #[default]
    Target,
    Protect,
    Skip,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Self::Target => "정리",
            Self::Protect => "보호",
            Self::Skip => "제외",
        }
    }
}

pub type Roots = Vec<(PathBuf, Role)>;
pub fn resolved(rs: &Roots) -> Roots {
    rs.iter()
        .map(|(p, r)| {
            let path = check_dirs(p)
                .and_then(|_| fs::canonicalize(p))
                .unwrap_or_else(|_| p.clone());
            (path, *r)
        })
        .collect()
}

pub fn role(p: &Path, roots: &Roots) -> Role {
    roots
        .iter()
        .filter(|(r, _)| p.starts_with(r))
        .map(|x| x.1)
        .max()
        .unwrap_or(Role::Skip)
}

pub type Id = (u64, [u8; 16]);
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Meta {
    pub id: Id,
    pub size: u64,
    pub alloc: u64,
    pub modified: i64,
    pub changed: i64,
    pub created: i64,
    pub attrs: u32,
    pub links: u32,
}

impl Meta {
    pub fn seconds(self) -> u64 {
        (self.modified as u64 / 10000000).saturating_sub(11644473600)
    }
}

fn info<T: Default>(file: &File, kind: i32) -> io::Result<T> {
    let mut v = T::default();
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            kind,
            (&mut v as *mut T).cast(),
            size_of::<T>() as _,
        )
    } == 0
    {
        Err(io::Error::last_os_error())
    } else {
        Ok(v)
    }
}

pub fn meta(file: &File) -> io::Result<Meta> {
    let a: FILE_ID_INFO = info(file, FileIdInfo)?;
    let b: FILE_BASIC_INFO = info(file, FileBasicInfo)?;
    let s: FILE_STANDARD_INFO = info(file, FileStandardInfo)?;
    if s.DeletePending || skip_attr(b.FileAttributes) || a.FileId.Identifier == [0; 16] {
        return Err(io::Error::other("정체성 미확인"));
    }
    Ok(Meta {
        id: (a.VolumeSerialNumber, a.FileId.Identifier),
        size: s.EndOfFile as _,
        alloc: s.AllocationSize as _,
        modified: b.LastWriteTime,
        changed: b.ChangeTime,
        created: b.CreationTime,
        attrs: b.FileAttributes,
        links: s.NumberOfLinks,
    })
}

pub fn open(p: &Path, body: bool) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(if body {
            GENERIC_READ
        } else {
            FILE_READ_ATTRIBUTES
        })
        .share_mode(if body { FILE_SHARE_READ } else { 7 })
        .custom_flags(
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_NO_RECALL,
        )
        .open(p)
}

pub fn skip_attr(a: u32) -> bool {
    a & (0x400000 | 0x40000 | FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

pub fn check_dirs(p: &Path) -> io::Result<()> {
    let mut dirs: Vec<_> = p.ancestors().collect();
    dirs.reverse();
    for d in dirs {
        let m = fs::symlink_metadata(d)?;
        if !m.is_dir() || skip_attr(m.file_attributes()) {
            return Err(io::Error::other("연결 또는 온라인 전용 폴더"));
        }
    }
    Ok(())
}

pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub key: String,
    pub cho: String,
    pub ext: String,
    pub meta: Meta,
    pub role: Role,
    pub unknown_link: bool,
}

impl Entry {
    pub fn new(path: PathBuf, meta: Meta, role: Role) -> Self {
        let name = fold(&path.file_name().unwrap_or_default().to_string_lossy());
        let ext = fold(&path.extension().unwrap_or_default().to_string_lossy());
        Self {
            key: fold(&show(&path)),
            cho: initials(&name),
            name,
            ext,
            path,
            unknown_link: false,
            meta,
            role,
        }
    }
    pub fn reader(&self) -> io::Result<File> {
        check_dirs(self.path.parent().unwrap())?;
        let f = open(&self.path, true)?;
        if meta(&f)? != self.meta {
            return Err(io::Error::other("파일 변경"));
        }
        Ok(f)
    }
    pub fn sensitive(&self) -> bool {
        self.unknown_link
            || self.key.contains("chat")
            || self.key.contains("대화")
            || self.key.contains("비밀")
            || self.key.contains("secret")
            || self.key.contains("token")
            || self.key.contains("password")
            || self.key.contains("credential")
            || self.key.contains("비밀번호")
            || self.key.contains("key")
            || self.key.contains("인증")
            || self.key.contains("profile")
            || self.key.contains("cookie")
            || self.key.contains("history")
            || self.key.contains("wallet")
            || self.key.contains("login")
            || self.key.contains("private")
            || managed(&self.path)
    }
    pub fn plain(&self, needle: &str, c: &Control) -> Result<bool, &'static str> {
        if !matches!(
            self.ext.as_str(),
            "txt"
                | "md"
                | "rs"
                | "py"
                | "c"
                | "cpp"
                | "h"
                | "java"
                | "js"
                | "ts"
                | "css"
                | "html"
                | "csv"
                | "log"
                | "go"
        ) || self.sensitive()
        {
            return Err("평문 제외");
        }
        if self.meta.size > 8 << 20 {
            return Err("평문 8MiB 초과");
        }
        let mut f = self.reader().map_err(|_| "읽기 실패")?;
        let mut v = Vec::new();
        let mut b = [0; 32768];
        loop {
            let n = f.read(&mut b).map_err(|_| "읽기 실패")?;
            if n == 0 {
                break;
            }
            if !c.tick(n) {
                return Err("취소");
            }
            v.extend_from_slice(&b[..n]);
        }
        if meta(&f).ok() != Some(self.meta) {
            return Err("검사 중 변경");
        }
        Ok(fold(&decode(&v)?).contains(needle))
    }
}

pub fn excluded(p: &Path) -> bool {
    p.iter().any(|x| {
        let s = x.to_string_lossy().to_lowercase();
        matches!(
            s.as_str(),
            "windows"
                | "program files"
                | "program files (x86)"
                | "programdata"
                | "system volume information"
                | "$recycle.bin"
                | "appdata"
                | ".ssh"
                | ".aws"
                | ".gnupg"
                | ".azure"
                | ".kube"
                | ".codex"
                | ".env"
                | "credentials"
                | "user data"
                | "profiles"
                | ".finder-vault"
                | "hacknyangfinder.exe"
                | "ntuser.dat"
                | "id_rsa"
                | "id_ed25519"
        ) || s.starts_with(".env.")
            || s.ends_with(".pem")
            || s.ends_with(".pfx")
            || s.ends_with(".key")
    })
}

pub fn available(p: &Path) -> bool {
    !excluded(p) && check_dirs(p).is_ok() && open(p, false).and_then(|f| meta(&f)).is_ok()
}

pub fn managed(p: &Path) -> bool {
    p.iter().any(|x| {
        matches!(
            x.to_string_lossy().to_lowercase().as_str(),
            ".git"
                | "node_modules"
                | "target"
                | "build"
                | "dist"
                | ".venv"
                | "backup"
                | "backups"
                | ".cache"
                | "packages"
                | "virtual machines"
                | "백업"
        )
    })
}

pub type Rows = Vec<Arc<Entry>>;
#[derive(Clone, Default)]
pub struct Control {
    pub stop: Arc<AtomicBool>,
    pub pause: Arc<AtomicBool>,
    pub quiet: Arc<AtomicBool>,
    pub bytes: Arc<std::sync::atomic::AtomicU64>,
}

impl Control {
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed)
    }
    pub fn tick(&self, n: usize) -> bool {
        self.bytes.fetch_add(n as _, Ordering::Relaxed);
        if self.quiet.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(if n == 0 {
                1
            } else {
                (n / 8192 + 1) as u64
            }));
        }
        while self.pause.load(Ordering::Relaxed) && !self.stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(20))
        }
        !self.stop.load(Ordering::Relaxed)
    }
}

#[derive(Default, Clone)]
pub struct Report {
    pub issues: BTreeMap<String, usize>,
    pub ids: Vec<(PathBuf, Id)>,
    pub count: usize,
}

impl Report {
    pub fn issue(&mut self, s: &str) {
        *self.issues.entry(s.into()).or_default() += 1
    }
    fn error(&mut self, e: io::Error) {
        self.issue(match e.raw_os_error() {
            Some(5) => "접근 거부",
            Some(32) => "사용 중",
            Some(206) => "긴 경로",
            Some(2 | 3) => "연결 끊김·변경",
            _ => "읽기·식별 실패",
        })
    }
    pub fn summary(&self) -> String {
        self.issues
            .iter()
            .map(|(s, n)| format!("{s} {n}"))
            .collect::<Vec<_>>()
            .join(" · ")
    }
    pub fn valid(&self) -> bool {
        self.ids.iter().all(|(p, id)| {
            local(p).is_ok()
                && check_dirs(p).is_ok()
                && open(p, false)
                    .and_then(|f| meta(&f))
                    .is_ok_and(|m| m.id == *id)
        })
    }
}

pub fn scan(roots: &Roots, c: &Control, mut emit: impl FnMut(Rows, &Report)) -> Report {
    let roots = &resolved(roots);
    let mut report = Report::default();
    let mut seen = HashSet::new();
    let mut batch = vec![];
    // 여러 이름이 있는 객체는 끝까지 정책을 모은 뒤에만 공개한다.
    let mut links = BTreeMap::<Id, Vec<Entry>>::new();
    let mut stack = vec![];
    let own = std::env::current_exe()
        .ok()
        .and_then(|p| fs::canonicalize(p).ok());
    for (p, r) in roots {
        if *r == Role::Skip {
            continue;
        }
        if excluded(p) || check_dirs(p).is_err() {
            report.issue("범위 제외·연결 확인");
            continue;
        }
        match open(p, false).and_then(|f| meta(&f)) {
            Ok(m) => {
                report.ids.push((p.clone(), m.id));
                stack.push(p.clone())
            }
            Err(e) => report.error(e),
        }
    }
    while let Some(dir) = stack.pop() {
        if !c.tick(0) {
            return report;
        }
        if !seen.insert(dir.clone()) {
            continue;
        }
        if role(&dir, roots) == Role::Skip {
            report.issue("지정 제외");
            continue;
        }
        if check_dirs(&dir).is_err() {
            report.issue("경로 변경");
            continue;
        }
        let iter = match fs::read_dir(&dir) {
            Ok(it) => it,
            Err(e) => {
                report.error(e);
                continue;
            }
        };
        for item in iter {
            if !c.tick(0) {
                return report;
            }
            let item = match item {
                Ok(x) => x,
                Err(e) => {
                    report.error(e);
                    continue;
                }
            };
            let p = item.path();
            if own.as_ref() == Some(&p)
                || excluded(Path::new(&item.file_name()))
                || role(&p, roots) == Role::Skip
            {
                report.issue("기본·지정 제외");
                continue;
            }
            let m = match item.metadata() {
                Ok(x) => x,
                Err(e) => {
                    report.error(e);
                    continue;
                }
            };
            if skip_attr(m.file_attributes()) {
                report.issue("링크·온라인 전용");
                continue;
            }
            if m.is_dir() {
                stack.push(p);
                continue;
            }
            match open(&p, false).and_then(|f| meta(&f)) {
                Ok(m) => {
                    let row = Entry::new(p.clone(), m, role(&p, roots));
                    if m.links > 1 {
                        links.entry(m.id).or_default().push(row);
                        continue;
                    }
                    batch.push(Arc::new(row));
                    report.count += 1;
                    if batch.len() == 256 || report.count == 1 {
                        emit(std::mem::take(&mut batch), &report)
                    }
                }
                Err(e) => report.error(e),
            }
        }
    }
    for (_, entries) in links {
        if !c.tick(0) {
            return report;
        }
        let hidden = entries
            .iter()
            .any(|r| r.sensitive() || r.meta.links as usize != entries.len());
        let policy = entries
            .iter()
            .map(|r| r.role)
            .max()
            .unwrap_or(Role::Protect);
        for mut entry in entries {
            entry.role = policy;
            entry.unknown_link = hidden;
            if hidden {
                entry.role = Role::Protect;
            }
            batch.push(Arc::new(entry));
            report.count += 1;
            if batch.len() == 256 {
                emit(std::mem::take(&mut batch), &report)
            }
        }
    }
    emit(batch, &report);
    report
}

pub struct Watch(Vec<HANDLE>);
impl Watch {
    pub fn start(rs: &Roots) -> Self {
        Self(
            rs.iter()
                .filter(|(p, r)| *r != Role::Skip && !excluded(p) && check_dirs(p).is_ok())
                .map(|(p, _)| unsafe { FindFirstChangeNotificationW(wide(p).as_ptr(), 1, 0x1f) })
                .collect(),
        )
    }
    pub fn changed(&self) -> bool {
        self.0.iter().any(|h| {
            *h != INVALID_HANDLE_VALUE && unsafe { WaitForSingleObject(*h, 0) } != WAIT_TIMEOUT
        })
    }
    pub fn failed(&self) -> bool {
        self.0.contains(&INVALID_HANDLE_VALUE)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for &h in &self.0 {
            if h != INVALID_HANDLE_VALUE {
                unsafe {
                    FindCloseChangeNotification(h);
                }
            }
        }
    }
}
