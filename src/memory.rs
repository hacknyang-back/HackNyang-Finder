//! 사용자가 명시적으로 남긴 한 회차. 자동 열기나 평문 대체 경로는 없다.
use crate::{collections::*, scan::*};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::Arc,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{
            Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, Cryptography::*, *,
        },
        Storage::FileSystem::*,
        System::Com::CoTaskMemFree,
        UI::Shell::*,
    },
    core::w,
};
const MAX: usize = 16 << 20;
const BAD: &str = "목록을 읽지 못했어요. 보호 상태, 형식이나 크기를 확인하세요.";
const IO: &str = "기록을 바꾸지 못했어요. 권한과 저장 공간, 다른 창을 확인하세요.";
const CONFLICT: &str = "다른 창의 기록이 있거나 변경됐어요. 이전 기록을 먼저 확인하세요.";
type Result<T> = std::result::Result<T, &'static str>;

pub fn crypt(input: &[u8], seal: bool) -> Result<Vec<u8>> {
    if input.is_empty() || input.len() > MAX + 4096 {
        return Err(BAD);
    }
    unsafe {
        let b = CRYPT_INTEGER_BLOB {
            cbData: input.len() as _,
            pbData: input.as_ptr().cast_mut(),
        };
        let salt = b"HackNyangFinder-08-local";
        let entropy = CRYPT_INTEGER_BLOB {
            cbData: salt.len() as _,
            pbData: salt.as_ptr().cast_mut(),
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        let ok = if seal {
            CryptProtectData(
                &b,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &b,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(BAD);
        }
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(data)
    }
}
struct Writer(Vec<u8>);
impl Writer {
    fn n(&mut self, n: u64) {
        self.0.extend(n.to_le_bytes())
    }
    fn string(&mut self, s: &str) -> Result<()> {
        if s.len() > 65536 || self.0.len() + s.len() > MAX {
            return Err(BAD);
        }
        self.n(s.len() as u64);
        self.0.extend(s.as_bytes());
        Ok(())
    }
    fn path(&mut self, p: &Path) -> Result<()> {
        self.string(p.to_str().ok_or(BAD)?)
    }
    fn id(&mut self, id: Id) {
        self.n(id.0);
        self.0.extend(id.1)
    }
    fn key(&mut self, k: &Key) -> Result<()> {
        self.path(&k.path)?;
        self.id(k.id);
        for n in [
            k.born as u64,
            k.changed as u64,
            k.modified as u64,
            k.size,
            k.role as u64,
        ] {
            self.n(n)
        }
        Ok(())
    }
}
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or(BAD)?;
        self.0 = b;
        Ok(a)
    }
    fn n(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn count(&mut self, max: usize) -> Result<usize> {
        let n = self.n()? as usize;
        if n > max { Err(BAD) } else { Ok(n) }
    }
    fn string(&mut self) -> Result<String> {
        let n = self.count(65536)?;
        let s = std::str::from_utf8(self.take(n)?).map_err(|_| BAD)?;
        if s.contains('\0') {
            return Err(BAD);
        }
        Ok(s.to_owned())
    }
    fn path(&mut self) -> Result<PathBuf> {
        let p = PathBuf::from(self.string()?);
        if !p.is_absolute() || !p.to_string_lossy().starts_with(r"\\?\") {
            return Err(BAD);
        }
        Ok(p)
    }
    fn role(&mut self) -> Result<Role> {
        Ok(match self.count(2)? {
            0 => Role::Target,
            1 => Role::Protect,
            _ => Role::Skip,
        })
    }
    fn id(&mut self) -> Result<Id> {
        Ok((self.n()?, self.take(16)?.try_into().unwrap()))
    }
    fn key(&mut self) -> Result<Key> {
        Ok(Key {
            path: self.path()?,
            id: self.id()?,
            born: self.n()? as i64,
            changed: self.n()? as i64,
            modified: self.n()? as i64,
            size: self.n()?,
            role: self.role()?,
        })
    }
}
pub struct Record {
    pub desk: crate::drawer::Desk,
    pub scope: Scope,
    pub book: Book,
    pub list: Option<Baseline>,
}
impl Record {
    pub fn snapshot(scope: Scope, book: &Book, rows: &Rows, save_list: bool) -> Result<Self> {
        if scope.ids.is_empty()
            || scope.roots.len() > 64
            || book.albums.iter().any(|a| a.scope != scope)
        {
            return Err("현재 범위와 동일한 모음만 함께 기억할 수 있어요.");
        }
        let mut b = book.clone();
        // 태그·검토와 무관한 대량 결과는 경로와 식별자를 복제하지 않는다.
        let wanted = book
            .tags
            .keys()
            .chain(book.reviewed.iter())
            .chain(book.dismissed.iter().flat_map(|(x, y)| [x, y]))
            .map(|k| k.path.as_os_str())
            .collect::<std::collections::HashSet<_>>();
        let live = rows
            .iter()
            .take(if wanted.is_empty() { 0 } else { rows.len() })
            .filter(|r| wanted.contains(r.path.as_os_str()) && !r.sensitive())
            .map(|r| Key::from(r.as_ref()))
            .collect::<std::collections::BTreeSet<_>>();
        Arc::make_mut(&mut b.tags).retain(|k, _| live.contains(k));
        Arc::make_mut(&mut b.reviewed).retain(|k| live.contains(k));
        Arc::make_mut(&mut b.dismissed).retain(|(x, y)| live.contains(x) && live.contains(y));
        if !save_list {
            b.baseline = None
        }
        let list = if save_list {
            if rows.len() > 100_000 {
                return Err("이름 목록은 10만 개까지 기억할 수 있어요.");
            }
            Some(Baseline {
                scope: scope.clone(),
                time: now(),
                files: rows
                    .iter()
                    .filter(|r| !r.sensitive())
                    .map(|r| (r.path.clone(), Key::from(r.as_ref())))
                    .collect(),
            })
        } else {
            None
        };
        Ok(Self {
            scope,
            book: b,
            desk: Default::default(),
            list,
        })
    }
    fn pack(&self) -> Result<Vec<u8>> {
        let mut w = Writer(b"FINDER08\x03".to_vec());
        w.n(self.scope.roots.len() as _);
        for (p, r) in &self.scope.roots {
            w.path(p)?;
            w.n(*r as _)
        }
        w.n(self.scope.ids.len() as _);
        for (p, id) in &self.scope.ids {
            w.path(p)?;
            w.id(*id)
        }
        w.n(self.book.albums.len() as _);
        for a in &self.book.albums {
            w.string(&a.name)?;
            w.string(a.rule.as_deref().unwrap_or(""))?;
            w.n(a.picks.len() as _);
            for (k, yes) in &a.picks {
                w.key(k)?;
                w.n(if a.cover.as_ref() == Some(k) {
                    2
                } else {
                    *yes as u64
                })
            }
        }
        w.n(self.book.tags.values().map(|ts| ts.len() as u64).sum());
        for (k, tags) in self.book.tags.iter() {
            for tag in tags {
                w.key(k)?;
                w.string(tag)?;
            }
        }
        w.n(self.book.reviewed.len() as _);
        for k in self.book.reviewed.iter() {
            w.key(k)?
        }
        w.n(self.book.dismissed.len() as _);
        for (a, b) in self.book.dismissed.iter() {
            w.key(a)?;
            w.key(b)?
        }
        for opt in [self.book.baseline.as_deref(), self.list.as_ref()] {
            if let Some(list) = opt.filter(|s| s.scope == self.scope) {
                w.n(list.time);
                w.n(list.files.len() as _);
                for k in list.files.values() {
                    w.key(k)?
                }
            } else {
                w.n(0)
            }
        }
        self.desk.check(&self.scope)?;
        serde_json::to_writer(&mut w.0, &self.desk).map_err(|_| BAD)?;
        if w.0.len() > MAX {
            return Err(BAD);
        }
        Ok(w.0)
    }
    fn unpack(data: &[u8]) -> Result<Self> {
        let modern = data.starts_with(b"FINDER08\x03");
        let mut r = Reader(if modern {
            &data[9..]
        } else {
            data.strip_prefix(b"FINDER08\x02").ok_or(BAD)?
        });
        let mut scope = Scope::default();
        for _ in 0..r.count(64)? {
            scope.roots.push((r.path()?, r.role()?))
        }
        for _ in 0..r.count(64)? {
            scope.ids.push((r.path()?, r.id()?))
        }
        let mut book = Book::default();
        for _ in 0..r.count(128)? {
            let name = r.string()?;
            let rule = r.string()?;
            book.named(&name, (!rule.is_empty()).then_some(rule), &scope, 66)
                .map_err(|_| BAD)?;
            let a = book.edit(&scope).map_err(|_| BAD)?;
            for _ in 0..r.count(LIMIT)? {
                let k = r.key()?;
                let n = r.count(2)?;
                if n == 2 && a.cover.replace(k.clone()).is_some() {
                    return Err(BAD);
                }
                if a.picks.insert(k, n != 0).is_some() {
                    return Err(BAD);
                }
            }
        }
        for _ in 0..r.count(LIMIT)? {
            book.tag(vec![r.key()?], &r.string()?, true)
                .map_err(|_| BAD)?;
        }
        for _ in 0..r.count(LIMIT)? {
            Arc::make_mut(&mut book.reviewed).insert(r.key()?);
        }
        for _ in 0..r.count(LIMIT)? {
            Arc::make_mut(&mut book.dismissed).insert((r.key()?, r.key()?));
        }
        let mut read_list = || -> Result<Option<Baseline>> {
            let time = r.n()?;
            if time == 0 {
                return Ok(None);
            }
            let mut list = Baseline {
                scope: scope.clone(),
                time,
                ..Default::default()
            };
            for _ in 0..r.count(100_000)? {
                let k = r.key()?;
                if list.files.insert(k.path.clone(), k).is_some() {
                    return Err(BAD);
                }
            }
            Ok(Some(list))
        };
        book.baseline = read_list()?.map(Arc::new);
        let list = read_list()?;
        let desk: crate::drawer::Desk = if modern {
            serde_json::from_slice(r.0).map_err(|_| BAD)?
        } else if r.0.is_empty() {
            Default::default()
        } else {
            return Err(BAD);
        };
        desk.check(&scope)?;
        Ok(Self {
            scope,
            book,
            list,
            desk,
        })
    }
}
pub fn location() -> Result<PathBuf> {
    if let Some(d) = crate::home::data() {
        return Ok(d.join("HackNyangFinder08"));
    }
    unsafe {
        let mut ptr = null_mut();
        if SHGetKnownFolderPath(
            &FOLDERID_LocalAppData,
            KF_FLAG_DONT_VERIFY as u32,
            null_mut(),
            &mut ptr,
        ) < 0
        {
            return Err(IO);
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1
        }
        let s = String::from_utf16(std::slice::from_raw_parts(ptr, len));
        CoTaskMemFree(ptr.cast());
        let p = local(Path::new(&s.map_err(|_| IO)?)).map_err(|_| IO)?;
        if !p.ends_with("AppData\\Local") {
            return Err(IO);
        }
        Ok(p.join("HackNyangFinder08"))
    }
}
pub fn private_dir(p: &Path) -> Result<()> {
    unsafe {
        let mut sd = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;OICI;FA;;;OW)"),
            1,
            &mut sd,
            null_mut(),
        ) == 0
        {
            return Err(IO);
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as _,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let ok = CreateDirectoryW(wide(p).as_ptr(), &sa);
        let err = GetLastError();
        LocalFree(sd);
        if ok == 0 && err != ERROR_ALREADY_EXISTS {
            return Err(IO);
        }
        Ok(())
    }
}
fn guard(dir: &Path, create: bool) -> Result<Vec<File>> {
    let mut guards = vec![];
    for p in dir.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if p == dir && create {
            private_dir(p)?
        }
        let f = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(
                FILE_FLAG_OPEN_REPARSE_POINT
                    | FILE_FLAG_BACKUP_SEMANTICS
                    | FILE_FLAG_OPEN_NO_RECALL,
            )
            .open(p)
            .map_err(|_| IO)?;
        if meta(&f).map_err(|_| IO)?.attrs & FILE_ATTRIBUTE_DIRECTORY == 0 {
            return Err(IO);
        }
        guards.push(f)
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(create)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(dir.join("access.lock"))
        .map_err(|_| IO)?;
    let m = meta(&lock).map_err(|_| IO)?;
    if m.links != 1 || m.size != 0 {
        return Err(IO);
    }
    guards.push(lock);
    Ok(guards)
}
fn ciphertext(dir: &Path) -> Result<(Vec<u8>, Meta)> {
    let mut f = open(&dir.join("memory.dat"), true).map_err(|_| IO)?;
    let m = meta(&f).map_err(|_| BAD)?;
    if m.links != 1 || m.size > (MAX + 4096) as u64 {
        return Err(BAD);
    }
    let mut data = Vec::new();
    f.read_to_end(&mut data).map_err(|_| IO)?;
    Ok((data, m))
}
fn read(dir: &Path) -> Result<(Record, Meta)> {
    let (data, m) = ciphertext(dir)?;
    Ok((Record::unpack(&crypt(&data, false)?)?, m))
}
pub fn load(dir: &Path) -> Result<(Record, Meta)> {
    let _pins = guard(dir, false)?;
    read(dir)
}
pub fn save(dir: &Path, record: Option<&Record>, expected: Option<Meta>) -> Result<Option<Meta>> {
    let blob = record
        .map(|r| {
            // 기존 파일을 교체하기 전에 새 기록의 복호화와 읽기까지 확인한다.
            let data = crypt(&r.pack()?, true)?;
            Record::unpack(&crypt(&data, false)?)?;
            Result::Ok(data)
        })
        .transpose()?;
    let _pins = guard(dir, blob.is_some())?;
    let path = dir.join("memory.dat");
    if let Some(old) = expected {
        if read(dir)?.1 != old {
            return Err(CONFLICT);
        }
    } else if path.try_exists().map_err(|_| IO)? || blob.is_none() {
        return Err(CONFLICT);
    }
    if let Some(data) = blob {
        let temp = dir.join(format!(
            "pending-{}-{}.dat",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| IO)?
                .as_nanos()
        ));
        use std::os::windows::io::AsRawHandle;
        let mut f = OpenOptions::new()
            .access_mode(GENERIC_WRITE | DELETE)
            .create_new(true)
            .share_mode(0)
            .open(&temp)
            .map_err(|_| IO)?;
        let handle = f.as_raw_handle();
        let pending = |delete| {
            let flag = FILE_DISPOSITION_INFO { DeleteFile: delete };
            if unsafe {
                SetFileInformationByHandle(
                    handle,
                    FileDispositionInfo,
                    (&flag as *const FILE_DISPOSITION_INFO).cast(),
                    size_of::<FILE_DISPOSITION_INFO>() as _,
                )
            } == 0
            {
                Err(IO)
            } else {
                Ok(())
            }
        };
        pending(true)?;
        f.write_all(&data)
            .and_then(|_| f.sync_all())
            .map_err(|_| IO)?;
        #[cfg(test)]
        if std::env::var_os("FINDER08_TEST_BREAK").as_deref()
            == Some(std::ffi::OsStr::new("memory"))
        {
            std::process::exit(81)
        }
        pending(false)?;
        drop(f);
        if unsafe {
            MoveFileExW(
                wide(&temp).as_ptr(),
                wide(&path).as_ptr(),
                MOVEFILE_WRITE_THROUGH
                    | if expected.is_some() {
                        MOVEFILE_REPLACE_EXISTING
                    } else {
                        0
                    },
            )
        } == 0
        {
            return Err(IO);
        }
        let (stored, meta) = ciphertext(dir)?;
        if stored != data {
            return Err(IO);
        }
        Ok(Some(meta))
    } else {
        use std::os::windows::io::AsRawHandle;
        let f = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES | DELETE)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
            .open(&path)
            .map_err(|_| IO)?;
        if Some(meta(&f).map_err(|_| IO)?) != expected {
            return Err(CONFLICT);
        }
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        if unsafe {
            SetFileInformationByHandle(
                f.as_raw_handle(),
                FileDispositionInfo,
                (&info as *const FILE_DISPOSITION_INFO).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as _,
            )
        } == 0
        {
            return Err(IO);
        }
        Ok(None)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn f04_f05_protected_snapshot() {
        let root = crate::check::sandbox();
        fs::write(root.join("도커.txt"), "본문저장금지").unwrap();
        let roots = vec![(root.clone(), Role::Target)];
        let (rows, rep) = crate::check::collect(&roots);
        let scope = Scope::new(&roots, &rep);
        let mut b = Book::default();
        b.named("교재", None, &scope, 66).unwrap();
        let dir = root.join("store");
        let minimal = Record::snapshot(scope.clone(), &b, &rows, false).unwrap();
        assert!(
            !minimal
                .pack()
                .unwrap()
                .windows("도커".len())
                .any(|x| x == "도커".as_bytes())
        );
        b.tag(vec![Key::from(rows[0].as_ref())], "월요일", true)
            .unwrap();
        let list = Record::snapshot(scope, &b, &rows, true).unwrap();
        let data = list.pack().unwrap();
        assert_eq!(Record::unpack(&data).unwrap().book.tags, b.tags);
        let mut old = data.clone();
        old[8] = 1;
        assert!(Record::unpack(&old).is_err());
        for i in 0..data.len() {
            assert!(Record::unpack(&data[..i]).is_err())
        }
        assert!(!dir.exists());
        let m = save(&dir, Some(&list), None).unwrap();
        let mut invalid = Record::snapshot(list.scope.clone(), &b, &rows, true).unwrap();
        invalid.scope.roots[0].0 = PathBuf::from("relative");
        let previous = fs::read(dir.join("memory.dat")).unwrap();
        assert!(save(&dir, Some(&invalid), m).is_err());
        assert_eq!(previous, fs::read(dir.join("memory.dat")).unwrap());
        assert_eq!(Some(load(&dir).unwrap().1), m);
        let pins = guard(&dir, false).unwrap();
        assert!(guard(&dir, false).is_err());
        drop(pins);
        let raw = fs::read(dir.join("memory.dat")).unwrap();
        assert!(!raw.windows("도커".len()).any(|x| x == "도커".as_bytes()));
        assert_eq!(load(&dir).unwrap().0.list.unwrap().files.len(), 1);
        assert!(save(&dir, Some(&minimal), None).is_err());
        let new = save(&dir, Some(&minimal), m).unwrap();
        assert!(save(&dir, None, m).is_err());
        assert!(load(&dir).unwrap().0.list.is_none());
        save(&dir, None, new).unwrap();
        assert!(load(&dir).is_err());
    }
}
