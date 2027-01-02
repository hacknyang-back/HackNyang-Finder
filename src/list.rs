//! 파인더의 목록. 폴더 하나가 한 조각이라서 바뀐 폴더만 새로 읽어 갈아 끼운다.
use crate::{query::fold, scan::*};
use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd, Ord)]
pub enum Kind {
    #[default]
    Other,
    Document,
    Picture,
    Video,
    Sound,
    Bundle,
    Program,
    Folder,
}
impl Kind {
    pub fn of(ext: &str) -> Self {
        match ext {
            "hwp" | "hwpx" | "doc" | "docx" | "ppt" | "pptx" | "xls" | "xlsx" | "pdf" | "txt"
            | "md" | "csv" | "rtf" | "odt" | "odp" | "ods" | "htm" | "html" | "epub" | "show"
            | "cell" | "hwt" | "ppsx" | "xlsm" | "docm" | "pptm" | "tsv" => Self::Document,
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "heic" | "heif" | "tif" | "tiff"
            | "svg" | "psd" | "ai" | "raw" | "dng" | "cr2" | "nef" | "arw" | "ico" => Self::Picture,
            "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" | "flv" | "ts" | "mpg"
            | "mpeg" | "3gp" => Self::Video,
            "mp3" | "wav" | "flac" | "m4a" | "aac" | "ogg" | "wma" | "opus" | "mid" => Self::Sound,
            "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "iso" | "img" | "alz"
            | "egg" | "cab" => Self::Bundle,
            _ if crate::shell::runs(ext) => Self::Program,
            _ => Self::Other,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Other => "파일",
            Self::Document => "문서",
            Self::Picture => "그림",
            Self::Video => "영상",
            Self::Sound => "소리",
            Self::Bundle => "묶음",
            Self::Program => "프로그램",
            Self::Folder => "폴더",
        }
    }
}

/// 본문을 읽은 결과. 못 읽은 이유도 사용자에게 그대로 말한다.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum State {
    Read = 0,
    Partial = 1,
    Secret = 2,
    Locked = 3,
    Big = 4,
    Broken = 5,
    Image = 6,
    Unsupported = 7,
    Empty = 8,
}
impl State {
    pub fn from(n: u8) -> Option<Self> {
        use State::*;
        [
            Read,
            Partial,
            Secret,
            Locked,
            Big,
            Broken,
            Image,
            Unsupported,
            Empty,
        ]
        .get(n as usize)
        .copied()
    }
    pub fn read(self) -> bool {
        matches!(self, Self::Read | Self::Partial | Self::Empty)
    }
    pub fn why(self) -> &'static str {
        match self {
            Self::Read => "",
            Self::Partial => "글이 아주 길어서 앞부분만 읽었어요",
            Self::Secret => "비밀번호나 열쇠일 수 있어 내용은 보지 않았어요",
            Self::Locked => "암호나 보호가 걸려 있어 내용을 못 봤어요",
            Self::Big => "너무 커서 내용을 못 봤어요",
            Self::Broken => "파일이 깨졌거나 형식이 달라 내용을 못 봤어요",
            Self::Image => "그림으로만 된 문서라 글자를 못 찾았어요",
            Self::Unsupported => "아직 읽을 수 없는 방식의 문서예요",
            Self::Empty => "글자가 없는 문서예요",
        }
    }
}

/// 글자는 디스크의 잠긴 파일에 있고, 기억에는 어디 있는지와 글자 조각 표시만 둔다.
pub struct Body {
    pub state: State,
    pub id: u64,
    pub at: u64,
    pub len: u32,
    pub marks: Box<[u64]>,
}
impl Body {
    pub fn none(state: State) -> Self {
        Self {
            state,
            id: 0,
            at: 0,
            len: 0,
            marks: Box::new([]),
        }
    }
    pub fn may_hold(&self, piece: &[u16]) -> bool {
        self.len > 0 && (piece.len() < 2 || piece.windows(2).all(|w| has(&self.marks, w)))
    }
}
fn slot(w: &[u16], bits: usize) -> usize {
    let n = (w[0] as u64) << 16 | w[1] as u64;
    (n.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as usize & (bits - 1)
}
fn has(marks: &[u64], w: &[u16]) -> bool {
    !marks.is_empty() && {
        let n = slot(w, marks.len() * 64);
        marks[n / 64] >> (n % 64) & 1 == 1
    }
}
/// 낱말이 아니라 이어진 두 글자마다 표시한다. 조사가 붙어도 찾을 수 있다.
pub fn marks(lines: &[Vec<u16>]) -> Box<[u64]> {
    let mut pairs = lines
        .iter()
        .flat_map(|l| l.windows(2).map(|w| (w[0] as u32) << 16 | w[1] as u32))
        .collect::<Vec<_>>();
    pairs.sort_unstable();
    pairs.dedup();
    let bits = (pairs.len() * 4).next_power_of_two().clamp(64, 1 << 16);
    let mut out = vec![0u64; bits / 64].into_boxed_slice();
    for p in pairs {
        let n = slot(&[(p >> 16) as u16, p as u16], bits);
        out[n / 64] |= 1 << (n % 64)
    }
    out
}

pub const CLOUD: u8 = 1;
pub struct Row {
    name: (u32, u16),
    key: (u32, u16),
    pub size: u64,
    pub modified: i64,
    pub created: i64,
    pub kind: Kind,
    pub flags: u8,
    /// 이름, 크기, 수정 시각이 같으면 본문도 같다고 본다. 한 번만 채운다.
    pub body: OnceLock<Arc<Body>>,
}

pub struct Folder {
    pub path: PathBuf,
    names: Vec<u16>,
    keys: Vec<u16>,
    pub rows: Vec<Row>,
}

/// 찾기용 모양. 대소문자와 띄어쓰기를 없앤다.
pub fn compact(s: &str) -> Vec<u16> {
    fold(s)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .encode_utf16()
        .collect()
}

impl Folder {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            names: vec![],
            keys: vec![],
            rows: vec![],
        }
    }
    pub fn add(&mut self, name: &[u16], size: u64, times: (i64, i64), folder: bool, flags: u8) {
        let text = String::from_utf16_lossy(name);
        let key = compact(&text);
        let ext = text
            .rsplit_once('.')
            .filter(|(s, _)| !s.is_empty())
            .map(|x| x.1.to_lowercase())
            .unwrap_or_default();
        self.rows.push(Row {
            name: (self.names.len() as _, name.len() as _),
            key: (self.keys.len() as _, key.len().min(u16::MAX as _) as _),
            size,
            modified: times.0,
            created: times.1,
            kind: if folder { Kind::Folder } else { Kind::of(&ext) },
            flags,
            body: OnceLock::new(),
        });
        self.names.extend_from_slice(name);
        self.keys.extend_from_slice(&key);
    }
    pub fn raw(&self, r: &Row) -> &[u16] {
        &self.names[r.name.0 as usize..][..r.name.1 as usize]
    }
    pub fn key(&self, r: &Row) -> &[u16] {
        &self.keys[r.key.0 as usize..][..r.key.1 as usize]
    }
    pub fn name(&self, r: &Row) -> String {
        String::from_utf16_lossy(self.raw(r))
    }
    pub fn file(&self, r: &Row) -> PathBuf {
        self.path.join(OsString::from_wide(self.raw(r)))
    }
    pub fn ext(&self, r: &Row) -> String {
        let name = self.name(r);
        name.rsplit_once('.')
            .filter(|(s, _)| !s.is_empty() && r.kind != Kind::Folder)
            .map(|x| x.1.to_lowercase())
            .unwrap_or_default()
    }
    fn same(&self, other: &Self) -> bool {
        self.names == other.names
            && self.rows.len() == other.rows.len()
            && self.rows.iter().zip(&other.rows).all(|(a, b)| {
                (a.name, a.size, a.modified, a.kind, a.flags)
                    == (b.name, b.size, b.modified, b.kind, b.flags)
            })
    }
    /// 바뀌지 않은 파일의 본문은 다시 읽지 않는다.
    fn inherit(&self, old: &Self) {
        let by = old
            .rows
            .iter()
            .filter(|r| r.body.get().is_some())
            .map(|r| (old.raw(r), r))
            .collect::<std::collections::HashMap<_, _>>();
        for r in &self.rows {
            if let Some(o) = by.get(self.raw(r))
                && (o.size, o.modified, o.flags) == (r.size, r.modified, r.flags)
                && let Some(body) = o.body.get()
            {
                let _ = r.body.set(body.clone());
            }
        }
    }
}

#[derive(Default, Clone)]
pub struct List(pub Vec<Arc<Folder>>);
impl List {
    pub fn find(&self, p: &Path) -> Result<usize, usize> {
        self.0.binary_search_by(|f| order(&f.path, p))
    }
    pub fn get(&self, p: &Path) -> Option<&Arc<Folder>> {
        self.find(p).ok().map(|i| &self.0[i])
    }
    /// 달라졌을 때만 참이다.
    pub fn put(&mut self, f: Folder) -> bool {
        match self.find(&f.path) {
            Ok(i) => {
                if f.same(&self.0[i]) {
                    return false;
                }
                f.inherit(&self.0[i]);
                self.0[i] = Arc::new(f)
            }
            Err(i) => self.0.insert(i, Arc::new(f)),
        }
        true
    }
    pub fn drop_tree(&mut self, p: &Path) -> bool {
        let n = self.0.len();
        self.0.retain(|f| !f.path.starts_with(p));
        n != self.0.len()
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.iter().map(|f| f.rows.len()).sum()
    }
    pub fn lookup(&self, p: &Path) -> Option<(&Arc<Folder>, &Row)> {
        let f = self.get(p.parent()?)?;
        let name = p.file_name()?.encode_wide().collect::<Vec<_>>();
        f.rows.iter().find(|r| f.raw(r) == name).map(|r| (f, r))
    }
}
fn order(a: &Path, b: &Path) -> std::cmp::Ordering {
    a.as_os_str().cmp(b.as_os_str())
}

#[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Root {
    pub path: PathBuf,
    /// 문서 속 글자도 읽는 곳인지.
    pub body: bool,
}

/// 경로의 `\\?\`를 뗀 보통 모양으로 통일한다.
pub fn plain(p: &Path) -> PathBuf {
    let s = p.as_os_str().encode_wide().collect::<Vec<_>>();
    if s.starts_with(&[92, 92, 63, 92]) {
        OsString::from_wide(&s[4..]).into()
    } else {
        p.into()
    }
}
pub fn long(p: &Path) -> PathBuf {
    if p.as_os_str().encode_wide().take(4).eq([92, 92, 63, 92]) {
        return p.into();
    }
    let mut s = OsString::from(r"\\?\");
    s.push(p);
    s.into()
}

/// 안을 들여다보지 않는 폴더. 비밀, 프로그램, 개발 도구가 만든 자료다.
pub fn closed(parent: &Path, name: &str) -> bool {
    let n = name.to_lowercase();
    matches!(
        n.as_str(),
        ".git"
            | ".svn"
            | "node_modules"
            | ".venv"
            | "__pycache__"
            | ".cache"
            | "$recycle.bin"
            | "system volume information"
            | "appdata"
            | ".ssh"
            | ".aws"
            | ".gnupg"
            | ".azure"
            | ".kube"
            | ".docker"
            | ".codex"
            | ".claude"
            | ".password-store"
            | "npki"
            | "gpki"
            | ".finder-vault"
    ) || n == crate::list::VAULT
        || parent.parent().is_none()
            && matches!(
                n.as_str(),
                "windows"
                    | "windows.old"
                    | "program files"
                    | "program files (x86)"
                    | "programdata"
                    | "recovery"
                    | "perflogs"
                    | "$windows.~bt"
                    | "$windows.~ws"
                    | "$winreagent"
                    | "documents and settings"
            )
}
pub const VAULT: &str = "파인더 보관함";

#[derive(Default)]
pub struct Skipped {
    pub links: usize,
    pub denied: usize,
}

/// 폴더 하나의 이름, 크기, 시각만 읽는다. 파일은 열지 않는다.
pub fn list(dir: &Path, skipped: &mut Skipped) -> io::Result<(Folder, Vec<PathBuf>)> {
    let mut pattern = long(dir).into_os_string();
    if !pattern.encode_wide().last().is_some_and(|c| c == 92) {
        pattern.push("\\")
    }
    pattern.push("*");
    let mut data = WIN32_FIND_DATAW::default();
    let h = unsafe {
        FindFirstFileExW(
            wide(&pattern).as_ptr(),
            FindExInfoBasic,
            (&mut data as *mut WIN32_FIND_DATAW).cast(),
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    struct Close(HANDLE);
    impl Drop for Close {
        fn drop(&mut self) {
            unsafe {
                FindClose(self.0);
            }
        }
    }
    let close = Close(h);
    let mut out = Folder::new(dir.into());
    let mut below = vec![];
    loop {
        let end = data.cFileName.iter().position(|&c| c == 0).unwrap_or(260);
        let name = &data.cFileName[..end];
        let a = data.dwFileAttributes;
        let folder = a & FILE_ATTRIBUTE_DIRECTORY != 0;
        let time = |t: FILETIME| (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64;
        'item: {
            if name == [46]
                || name == [46, 46]
                || a & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
            {
                break 'item;
            }
            // 오피스가 문서를 여는 동안 만드는 잠금 파일.
            if name.starts_with(&[126, 36]) {
                break 'item;
            }
            if a & FILE_ATTRIBUTE_REPARSE_POINT != 0 && !passable(data.dwReserved0) {
                skipped.links += 1;
                break 'item;
            }
            let cloud = a & ONLINE != 0;
            if folder {
                if closed(dir, &String::from_utf16_lossy(name)) {
                    break 'item;
                }
                if !cloud {
                    below.push(dir.join(OsString::from_wide(name)))
                }
            }
            out.add(
                name,
                (data.nFileSizeHigh as u64) << 32 | data.nFileSizeLow as u64,
                (time(data.ftLastWriteTime), time(data.ftCreationTime)),
                folder,
                if cloud { CLOUD } else { 0 },
            );
        }
        if unsafe { FindNextFileW(close.0, &mut data) } == 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
                return Err(e);
            }
            break;
        }
    }
    out.names.shrink_to_fit();
    out.keys.shrink_to_fit();
    out.rows.shrink_to_fit();
    Ok((out, below))
}

// 저장 모양. 숫자는 모두 리틀 엔디언이고 길이를 먼저 적는다.
const MAGIC: &[u8] = b"FINDERLIST\x01";
pub fn pack(roots: &[Root], list: &List, text: u64) -> Vec<u8> {
    let mut b = MAGIC.to_vec();
    let words = |b: &mut Vec<u8>, s: &[u16]| {
        b.extend((s.len() as u32).to_le_bytes());
        b.extend(s.iter().flat_map(|c| c.to_le_bytes()));
    };
    let path = |b: &mut Vec<u8>, p: &Path| {
        words(b, &p.as_os_str().encode_wide().collect::<Vec<_>>());
    };
    b.extend(text.to_le_bytes());
    b.extend((roots.len() as u32).to_le_bytes());
    for r in roots {
        path(&mut b, &r.path);
        b.push(r.body as u8)
    }
    b.extend((list.0.len() as u32).to_le_bytes());
    for f in &list.0 {
        path(&mut b, &f.path);
        b.extend((f.rows.len() as u32).to_le_bytes());
        for r in &f.rows {
            words(&mut b, f.raw(r));
            b.extend(r.size.to_le_bytes());
            b.extend(r.modified.to_le_bytes());
            b.extend(r.created.to_le_bytes());
            b.push((r.kind == Kind::Folder) as u8 | r.flags << 1);
            let Some(body) = r.body.get() else {
                b.push(255);
                continue;
            };
            b.push(body.state as u8);
            if body.len > 0 {
                b.push(1);
                b.extend(body.id.to_le_bytes());
                b.extend(body.at.to_le_bytes());
                b.extend(body.len.to_le_bytes());
                b.extend((body.marks.len() as u32).to_le_bytes());
                b.extend(body.marks.iter().flat_map(|m| m.to_le_bytes()))
            } else {
                b.push(0)
            }
        }
    }
    b
}

struct Cut<'a>(&'a [u8]);
impl<'a> Cut<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn small(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
    fn big(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn words(&mut self, max: usize) -> Option<Vec<u16>> {
        let n = self.small().filter(|n| *n <= max)?;
        let b = self.take(n * 2)?;
        Some(
            b.as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect(),
        )
    }
    fn path(&mut self) -> Option<PathBuf> {
        let p = PathBuf::from(OsString::from_wide(&self.words(32768)?));
        p.is_absolute().then_some(p)
    }
}
pub fn unpack(data: &[u8]) -> Option<(Vec<Root>, List, u64)> {
    let mut b = Cut(data.strip_prefix(MAGIC)?);
    let text = b.big()?;
    let mut roots = vec![];
    for _ in 0..b.small().filter(|n| *n <= 64)? {
        roots.push(Root {
            path: b.path()?,
            body: b.byte()? != 0,
        })
    }
    let n = b.small()?;
    let mut list = List(Vec::with_capacity(n.min(1 << 16)));
    for _ in 0..n {
        let mut f = Folder::new(b.path()?);
        for _ in 0..b.small()? {
            let name = b.words(1024)?;
            if name.is_empty() || name.iter().any(|c| matches!(c, 0 | 47 | 92 | 58)) {
                return None;
            }
            let (size, modified, created) = (b.big()?, b.big()? as i64, b.big()? as i64);
            let bits = b.byte()?;
            f.add(&name, size, (modified, created), bits & 1 != 0, bits >> 1);
            let state = b.byte()?;
            if state == 255 {
                continue;
            }
            let mut body = Body::none(State::from(state)?);
            if b.byte()? != 0 {
                (body.id, body.at, body.len) = (b.big()?, b.big()?, b.small()? as u32);
                let n = b.small().filter(|n| n.is_power_of_two() && *n <= 1024)?;
                body.marks = b
                    .take(n * 8)?
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|c| u64::from_le_bytes(*c))
                    .collect();
            }
            let _ = f.rows.last()?.body.set(Arc::new(body));
        }
        f.names.shrink_to_fit();
        f.keys.shrink_to_fit();
        f.rows.shrink_to_fit();
        if list
            .0
            .last()
            .is_some_and(|l| order(&l.path, &f.path).is_ge())
        {
            return None;
        }
        list.0.push(Arc::new(f))
    }
    b.0.is_empty().then_some((roots, list, text))
}

pub fn wide_name(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn names_links_and_reuse() {
        let root = plain(&crate::check::sandbox());
        for d in ["수업", ".git", "node_modules", ".ssh", "백업", "Windows"] {
            fs::create_dir(root.join(d)).unwrap();
            fs::write(root.join(d).join("안.txt"), "x").unwrap();
        }
        fs::write(root.join("도커 수업.PPTX"), "abc").unwrap();
        fs::write(root.join("~$도커 수업.PPTX"), "abc").unwrap();
        let mut skipped = Skipped::default();
        let (f, below) = list(&root, &mut skipped).unwrap();
        // 개발 도구와 비밀 폴더는 빠지고, 사용자가 만든 백업·Windows 폴더는 남는다.
        assert_eq!(below.len(), 3, "{below:?}");
        let r = f.rows.iter().find(|r| r.kind == Kind::Document).unwrap();
        assert_eq!(f.name(r), "도커 수업.PPTX");
        assert_eq!(f.key(r), wide_name("도커수업.pptx"));
        assert_eq!(r.size, 3);
        r.body
            .set(Arc::new(Body {
                state: State::Read,
                id: 7,
                at: 9,
                len: 40,
                marks: marks(&[compact("도커를 배우는 첫 시간")]),
            }))
            .ok()
            .unwrap();
        let mut l = List::default();
        assert!(l.put(f));
        assert!(!l.put(list(&root, &mut skipped).unwrap().0));
        fs::write(root.join("새 파일.txt"), "1").unwrap();
        assert!(l.put(list(&root, &mut skipped).unwrap().0));
        let (f, r) = l.lookup(&root.join("도커 수업.PPTX")).unwrap();
        let body = r.body.get().unwrap();
        assert!(body.may_hold(&compact("도커")) && !body.may_hold(&compact("리눅스 네트워크")));
        assert!(f.lookup_changed(&root, &mut skipped));
        let roots = vec![Root {
            path: root.clone(),
            body: true,
        }];
        let data = pack(&roots, &l, 3);
        let (again, copy, text) = unpack(&data).unwrap();
        assert_eq!((again, text, copy.len()), (roots, 3, l.len()));
        let (_, r) = copy.lookup(&root.join("도커 수업.PPTX")).unwrap();
        assert_eq!(r.body.get().unwrap().at, 9);
        for n in 0..data.len() {
            assert!(unpack(&data[..n]).is_none());
        }
        assert!(l.drop_tree(&root) && l.len() == 0);
    }
    impl Folder {
        fn lookup_changed(&self, root: &Path, s: &mut Skipped) -> bool {
            fs::write(root.join("도커 수업.PPTX"), "changed").unwrap();
            let (f, _) = list(root, s).unwrap();
            f.inherit(self);
            f.rows.iter().all(|r| r.body.get().is_none())
        }
    }
}
