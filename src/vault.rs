//! 생성한 시험 자료 전용. 배포 바이너리에는 모듈 전체가 없다.
use crate::{
    check::collect,
    digest::{Digest, hash},
    model::{View, render},
    plan::{eligible, ntfs, streams_ok},
    scan::*,
    space::{compare, volume},
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::Arc,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, *},
        Storage::FileSystem::*,
    },
    core::w,
};

type Result<T> = io::Result<T>;
fn require(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other("조건 변경 · 복구 확인 필요"))
    }
}

fn win(ok: i32) -> Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn pin(d: &Path) -> Result<File> {
    let f = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(d)?;
    require(meta(&f)?.attrs & FILE_ATTRIBUTE_DIRECTORY != 0 && ntfs(&f))?;
    Ok(f)
}

fn private_dir(p: &Path) -> Result<()> {
    unsafe {
        let mut sd = null_mut();
        win(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;OICI;FA;;;OW)"),
            1,
            &mut sd,
            null_mut(),
        ))?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as _,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let res = win(CreateDirectoryW(wide(p).as_ptr(), &sa));
        LocalFree(sd);
        res
    }
}

fn acl(f: &File) -> Result<Vec<u8>> {
    let mut v = vec![0; 65536];
    let mut n = 0;
    win(unsafe {
        GetKernelObjectSecurity(
            f.as_raw_handle(),
            OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            v.as_mut_ptr().cast(),
            65536,
            &mut n,
        )
    })?;
    v.truncate(n as usize);
    Ok(v)
}

fn fresh(p: &Path) -> Result<File> {
    OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(p)
}

fn locked(p: &Path, change: bool) -> Result<File> {
    let f = OpenOptions::new()
        .access_mode(GENERIC_READ | if change { DELETE } else { 0 })
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(p)?;
    let m = meta(&f)?;
    require(
        ntfs(&f)
            && streams_ok(&f)
            && m.links == 1
            && m.attrs & !(FILE_ATTRIBUTE_NORMAL | FILE_ATTRIBUTE_ARCHIVE) == 0,
    )?;
    Ok(f)
}

fn rename(f: &File, path: &Path) -> Result<()> {
    // ReplaceIfExists는 0을 유지하고 버퍼는 8바이트에 맞춘다.
    let name = wide(path);
    let len = (name.len() - 1) * 2;
    let mut buf = vec![0u64; (size_of::<FILE_RENAME_INFO>() + len).div_ceil(8)];
    let raw = buf.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    unsafe {
        (*raw).FileNameLength = len as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            std::ptr::addr_of_mut!((*raw).FileName).cast::<u16>(),
            name.len(),
        );
        win(SetFileInformationByHandle(
            f.as_raw_handle(),
            FileRenameInfo,
            raw.cast(),
            (buf.len() * 8) as _,
        ))
    }
}

fn same(a: &mut File, b: &mut File, c: &Control) -> Result<()> {
    a.rewind()?;
    b.rewind()?;
    let n = meta(a)?.size;
    require(compare(a, b, n, c)?)
}

fn verify(f: &mut File, expected: Digest) -> Result<()> {
    f.rewind()?;
    require(hash(f, &Control::default())? == expected)
}

fn at(p: &Path, id: Id) -> Result<()> {
    require(meta(&open(p, false)?)?.id == id)
}

fn absent(p: &Path) -> Result<()> {
    require(!p.try_exists()?)
}

const DATA: &[u8] = b"Finder recovery test\n";
const SOURCE: &str = "work/copy.txt";
const KEEP: &str = "safe/master.txt";
const DEST: &str = ".finder-vault/saved.txt";
const TEMP: &str = ".finder-vault/transfer.part";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Original,
    Stored,
    Review,
}

struct Trial {
    root: PathBuf,
    dirs: Vec<(PathBuf, Id, File)>,
    from: Meta,
    keep: Meta,
    digest: Digest,
    access: Vec<u8>,
    expires: Instant,
    locked: File,
    log: File,
    seq: usize,
}

impl Trial {
    // 사용자 경로나 플래그를 받지 않는다. 부모 핸들은 시험 종료까지 유지한다.
    fn new() -> Result<Self> {
        let base = local(Path::new(env!("CARGO_MANIFEST_DIR")))?;
        let mut dirs = vec![];
        let add = |p: &Path, dirs: &mut Vec<_>| -> Result<()> {
            let f = pin(p)?;
            dirs.push((p.to_owned(), meta(&f)?.id, f));
            Ok(())
        };
        let lab = base.join("lab");
        if let Err(e) = fs::create_dir(&lab)
            && e.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(e);
        }
        for p in lab.ancestors().collect::<Vec<_>>().into_iter().rev() {
            add(p, &mut dirs)?
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = lab.join(format!("vault-{}-{stamp}", std::process::id()));
        private_dir(&root)?;
        add(&root, &mut dirs)?;
        for name in ["work", "safe", ".finder-vault"] {
            let p = root.join(name);
            fs::create_dir(&p)?;
            add(&p, &mut dirs)?
        }
        let locked = fresh(&root.join("active.lock"))?;
        let log = fresh(&root.join("journal"))?;
        let digest = hash(&mut &DATA[..], &Control::default())?;
        let mut expected = vec![];
        for path in [SOURCE, KEEP] {
            let mut f = fresh(&root.join(path))?;
            f.write_all(DATA)?;
            f.sync_all()?;
            expected.push(meta(&f)?.id);
        }
        let roots = vec![
            (root.join("work"), Role::Target),
            (root.join("safe"), Role::Protect),
        ];
        let (rows, rep) = collect(&roots);
        let page = render(
            Arc::new(rows),
            &rep,
            &View {
                roots,
                mode: 31,
                col: -1,
                ..Default::default()
            },
            &Control::default(),
        )
        .map_err(io::Error::other)?;
        require(page.items.len() == 1)?;
        let r = page.file(&page.items[0]).unwrap();
        require(r.path == root.join(SOURCE) && r.meta.id == expected[0] && eligible(r).is_ok())?;
        let access = acl(&r.reader()?)?;
        let keep = meta(&open(&root.join(KEEP), false)?)?;
        require(keep.id == expected[1] && r.meta.id != keep.id)?;
        let mut x = Self {
            root,
            dirs,
            from: r.meta,
            keep,
            digest,
            access,
            expires: Instant::now() + Duration::from_secs(60),
            locked,
            log,
            seq: 0,
        };
        x.record(&format!(
            "계획 v1 {stamp} {SOURCE} {KEEP} {DEST} {:?} {:?} {:?}",
            x.from.id, x.keep.id, x.digest
        ))?;
        Ok(x)
    }
    fn record(&mut self, s: &str) -> Result<()> {
        let key = format!("{} {s}", self.seq);
        let d = hash(&mut key.as_bytes(), &Control::default())?;
        writeln!(self.log, "{key}|{d:x?}")?;
        self.log.sync_all()?;
        self.seq += 1;
        Ok(())
    }
    fn parents(&self) -> Result<()> {
        require(self.expires > Instant::now())?;
        for (p, id, f) in &self.dirs {
            require(meta(f)?.id == *id)?;
            at(p, *id)?
        }
        require(meta(&self.locked)?.links == 1 && meta(&self.log)?.links == 1)?;
        require(self.log.metadata()?.len() == (&self.log).stream_position()?)?;
        Ok(())
    }
    fn start(&self, restore: bool, c: &Control) -> Result<(File, File, PathBuf, PathBuf)> {
        self.parents()?;
        require(c.tick(0))?;
        let a = self.root.join(if restore { DEST } else { SOURCE });
        let b = self.root.join(if restore { SOURCE } else { DEST });
        absent(&b)?;
        let mut src = locked(&a, true)?;
        let mut safe = locked(&self.root.join(KEEP), false)?;
        require(
            meta(&src)? == self.from && meta(&safe)? == self.keep && acl(&src)? == self.access,
        )?;
        same(&mut src, &mut safe, c)?;
        verify(&mut src, self.digest)?;
        Ok((src, safe, a, b))
    }
    fn move_one(&mut self, restore: bool, c: &Control) -> Result<()> {
        let (mut f, mut keep, a, b) = self.start(restore, c)?;
        self.record(if restore {
            "복원 의도"
        } else {
            "보관 의도"
        })?;
        self.parents()?;
        at(&a, self.from.id)?;
        at(&self.root.join(KEEP), self.keep.id)?;
        require(c.tick(0) && meta(&f)? == self.from && meta(&keep)? == self.keep)?;
        rename(&f, &b)?;
        absent(&a)?;
        at(&b, self.from.id)?;
        same(&mut f, &mut keep, &Control::default())?;
        let after = meta(&f)?;
        require(
            after.id == self.from.id
                && after.created == self.from.created
                && after.modified == self.from.modified
                && after.attrs == self.from.attrs
                && acl(&f)? == self.access,
        )?;
        self.from = after;
        self.record(if restore {
            "복원 확인"
        } else {
            "보관 확인"
        })
    }
    // 별도 시험 볼륨이 없으므로 복사 절차는 동일 NTFS의 생성 자료에서만 모의한다.
    fn transfer_sim(&mut self, c: &Control, limit: u64, cut: u8) -> Result<()> {
        let (mut src, mut safe, a, b) = self.start(false, c)?;
        let tmp = self.root.join(TEMP);
        require(
            volume(b.parent().unwrap())
                .ok_or(io::ErrorKind::NotConnected)?
                .0
                .min(limit)
                >= self.from.alloc.max(self.from.size),
        )?;
        self.record("임시 복사 의도")?;
        let mut dst = fresh(&tmp)?;
        if cut == 5 {
            c.cancel()
        }
        src.rewind()?;
        let mut buf = [0u8; 8192];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            require(c.tick(n))?;
            dst.write_all(&buf[..n])?
        }
        dst.sync_all()?;
        let info = FILE_BASIC_INFO {
            CreationTime: self.from.created,
            LastWriteTime: self.from.modified,
            FileAttributes: self.from.attrs,
            ..Default::default()
        };
        win(unsafe {
            SetFileInformationByHandle(
                dst.as_raw_handle(),
                FileBasicInfo,
                (&info as *const FILE_BASIC_INFO).cast(),
                size_of::<FILE_BASIC_INFO>() as _,
            )
        })?;
        let dst_id = meta(&dst)?.id;
        dst.sync_all()?;
        drop(dst);
        self.record("임시 복사 완료")?;
        crash(cut, 1);
        let mut dst = locked(&tmp, true)?;
        let m = meta(&dst)?;
        require(
            m.id == dst_id
                && m.modified == self.from.modified
                && m.created == self.from.created
                && m.attrs == self.from.attrs
                && acl(&dst)? == self.access,
        )?;
        same(&mut src, &mut dst, c)?;
        self.record("대상 확정 의도")?;
        self.parents()?;
        at(&tmp, dst_id)?;
        rename(&dst, &b)?;
        at(&b, dst_id)?;
        self.record(&format!("대상 확인 {dst_id:?}"))?;
        crash(cut, 2);
        self.parents()?;
        at(&a, self.from.id)?;
        at(&self.root.join(KEEP), self.keep.id)?;
        require(
            meta(&src)? == self.from && meta(&safe)? == self.keep && acl(&dst)? == self.access,
        )?;
        same(&mut src, &mut safe, c)?;
        same(&mut dst, &mut safe, c)?;
        self.record("원래 경로 제거 의도")?;
        crash(cut, 3);
        self.parents()?;
        require(c.tick(0))?;
        at(&b, dst_id)?;
        at(&a, self.from.id)?;
        at(&self.root.join(KEEP), self.keep.id)?;
        require(meta(&src)? == self.from && meta(&safe)? == self.keep && meta(&dst)?.links == 1)?;
        let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
        win(unsafe {
            SetFileInformationByHandle(
                src.as_raw_handle(),
                FileDispositionInfo,
                (&disposition as *const FILE_DISPOSITION_INFO).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as _,
            )
        })?;
        drop(src);
        crash(cut, 4);
        absent(&a)?;
        at(&b, dst_id)?;
        verify(&mut dst, self.digest)?;
        self.record("이관 확인")
    }
}

fn crash(cut: u8, step: u8) {
    if cut == step {
        std::process::exit(70 + step as i32)
    }
}

// 저널의 문자열을 경로로 실행하지 않는다. 복구 확인은 읽기 전용이며 재실행하지 않는다.
fn recover(root: &Path) -> Result<State> {
    check_dirs(root)?;
    let log = fs::read_to_string(root.join("journal"))?;
    require(log.ends_with('\n'))?;
    let mut last = "";
    let mut identity = String::new();
    let mut destination = None;
    for (i, line) in log.lines().enumerate() {
        let (key, d) = line.split_once('|').ok_or(io::ErrorKind::InvalidData)?;
        require(
            key.starts_with(&format!("{i} "))
                && format!("{:x?}", hash(&mut key.as_bytes(), &Control::default())?) == d,
        )?;
        if i == 0 {
            require(key.contains("계획 v1"))?;
            identity = key.to_string()
        }
        if key.contains("대상 확인 ") {
            destination = Some(key.to_string())
        }
        last = key;
    }
    let matches = |name: &str| -> Result<bool> {
        let path = root.join(name);
        check_dirs(path.parent().unwrap())?;
        if !path.try_exists()? {
            return Ok(false);
        }
        let mut f = locked(&path, false)?;
        let id = meta(&f)?.id;
        let ids = if name == DEST {
            destination.as_ref().unwrap_or(&identity)
        } else {
            &identity
        };
        if name != TEMP {
            require(ids.contains(&format!("{id:?}")))?
        }
        verify(&mut f, hash(&mut &DATA[..], &Control::default())?)?;
        Ok(true)
    };
    require(matches(KEEP)?)?;
    let (a, b, t) = (matches(SOURCE)?, matches(DEST)?, matches(TEMP)?);
    Ok(match (a, b, t) {
        (true, false, false) if last.contains("계획") || last.ends_with("복원 확인") => {
            State::Original
        }
        (false, true, false)
            if last.ends_with("보관 확인")
                || last.ends_with("이관 확인")
                || last.ends_with("원래 경로 제거 의도") =>
        {
            State::Stored
        }
        _ => State::Review,
    })
}

#[test]
fn r01_r02() -> Result<()> {
    let mut t = Trial::new()?;
    let root = t.root.clone();
    let before = t.from;
    let c = Control::default();
    c.cancel();
    assert!(t.move_one(false, &c).is_err());
    assert_eq!(meta(&open(&root.join(SOURCE), false)?)?, before);
    let c = Control::default();
    t.move_one(false, &c)?;
    assert!(!root.join(SOURCE).try_exists()?);
    assert_eq!(fs::read(root.join(DEST))?, DATA);
    t.move_one(true, &c)?;
    assert_eq!(fs::read(root.join(SOURCE))?, DATA);
    assert_eq!(fs::read(root.join(KEEP))?, DATA);
    assert_eq!(t.from.id, before.id);
    assert_eq!(t.from.modified, before.modified);
    drop(t);
    assert_eq!(recover(&root)?, State::Original);
    println!("RESTORED {}", root.file_name().unwrap().to_string_lossy());
    Ok(())
}

#[test]
fn r03_r04_r06() -> Result<()> {
    let c = Control::default();
    let mut t = Trial::new()?;
    assert!(t.transfer_sim(&c, 0, 0).is_err());
    let mut interrupted = Trial::new()?;
    assert!(
        interrupted
            .transfer_sim(&Control::default(), u64::MAX, 5)
            .is_err()
    );
    assert_eq!(fs::read(interrupted.root.join(SOURCE))?, DATA);
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(t.root.join(SOURCE))?;
    assert!(t.move_one(false, &c).is_err());
    drop(lock);
    assert!(fs::rename(t.root.join("work"), t.root.join("rename")).is_err());
    assert!(fs::rename(t.root.join(".finder-vault"), t.root.join("swap")).is_err());
    let readonly = locked(&t.root.join(SOURCE), false)?;
    assert_eq!(
        rename(&readonly, &t.root.join(DEST)).unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    drop(readonly);
    let mut other = fresh(&t.root.join(DEST))?;
    other.write_all(b"new")?;
    drop(other);
    assert!(t.move_one(false, &c).is_err());
    assert_eq!(fs::read(t.root.join(DEST))?, b"new");
    let mut t = Trial::new()?;
    t.move_one(false, &c)?;
    let mut new = fresh(&t.root.join(SOURCE))?;
    new.write_all(b"new")?;
    drop(new);
    assert!(t.move_one(true, &c).is_err());
    assert_eq!(fs::read(t.root.join(SOURCE))?, b"new");
    assert_eq!(fs::read(t.root.join(DEST))?, DATA);
    let mut t = Trial::new()?;
    fs::rename(t.root.join(KEEP), t.root.join("old"))?;
    fresh(&t.root.join(KEEP))?.write_all(DATA)?;
    assert!(t.move_one(false, &c).is_err());
    let mut t = Trial::new()?;
    let root = t.root.clone();
    t.log.set_len(1)?;
    assert!(t.move_one(false, &c).is_err());
    drop(t);
    assert!(recover(&root).is_err());
    assert_eq!(fs::read(root.join(SOURCE))?, DATA);
    let mut t = Trial::new()?;
    t.dirs.last_mut().unwrap().1.0 ^= 1;
    assert!(t.move_one(false, &c).is_err());
    Ok(())
}

#[test]
fn r07_simulated() -> Result<()> {
    let mut t = Trial::new()?;
    let root = t.root.clone();
    t.transfer_sim(&Control::default(), u64::MAX, 0)?;
    drop(t);
    assert_eq!(recover(&root)?, State::Stored);
    Ok(())
}

#[test]
fn r05() -> Result<()> {
    if let Ok(s) = std::env::var("FINDER_TEST_INTERRUPT") {
        let mut t = Trial::new()?;
        println!("TRIAL {}", t.root.file_name().unwrap().to_string_lossy());
        std::io::stdout().flush()?;
        return t.transfer_sim(&Control::default(), u64::MAX, s.parse().unwrap());
    }
    for cut in 1..=4 {
        let out = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "vault::r05", "--nocapture"])
            .env("FINDER_TEST_INTERRUPT", cut.to_string())
            .output()?;
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            out.status.code(),
            Some(70 + cut),
            "{text} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let name = text
            .split_once("TRIAL ")
            .unwrap()
            .1
            .split_whitespace()
            .next()
            .unwrap();
        assert!(
            name.starts_with("vault-")
                && name.chars().all(|x| x.is_ascii_alphanumeric() || x == '-')
        );
        let root = local(Path::new(env!("CARGO_MANIFEST_DIR")))?
            .join("lab")
            .join(name);
        for _ in 0..2 {
            assert_eq!(
                recover(&root)?,
                if cut < 4 {
                    State::Review
                } else {
                    State::Stored
                }
            );
            assert_eq!(fs::read(root.join(KEEP))?, DATA);
            assert_eq!(
                fs::read(root.join(if cut == 4 { DEST } else { SOURCE }))?,
                DATA
            )
        }
    }
    Ok(())
}

#[test]
#[ignore = "독립 검사기에서 시험 전후 상태를 확인"]
fn witness() -> Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_OK, MessageBoxW};
    let mut t = Trial::new()?;
    let root = t.root.clone();
    let checkpoint = |name: &str| -> Result<()> {
        println!(
            "CHECK {name} {}",
            root.file_name().unwrap().to_string_lossy()
        );
        std::io::stdout().flush()?;
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        require(line.trim() == "NEXT")
    };
    checkpoint("BEFORE")?;
    t.move_one(false, &Control::default())?;
    checkpoint("STORED")?;
    t.move_one(true, &Control::default())?;
    drop(t);
    assert_eq!(recover(&root)?, State::Original);
    checkpoint("RESTORED")?;
    let text = format!(
        "생성 자료 · 같은 NTFS 볼륨\r\n\r\n보호한 원본  1개     master.txt\r\n보관 후 복원  1개     copy.txt  ({}바이트)\r\n\r\n원래 경로, 파일 ID, 수정 시각, 권한, 전체 내용 확인\r\n저널을 다시 열어 복원 상태를 확인했습니다.",
        DATA.len()
    );
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            w!("검색냥  /  시험 자료 복원 결과"),
            MB_OK,
        );
    }
    Ok(())
}

// 여러 시험 작업을 승인한 순서로만 처리한다. 첫 실패에서 멈추며,
// 성공한 항목의 저널은 각각 복원할 수 있도록 분리한다.
struct Approval {
    targets: Vec<(Id, Id, Id, Digest)>,
    expires: Instant,
}

impl Approval {
    fn review(tasks: &[Trial]) -> Result<Self> {
        let mut targets = Vec::new();
        for t in tasks {
            t.parents()?;
            targets.push((t.from.id, t.keep.id, meta(&t.locked)?.id, t.digest));
        }
        Ok(Self {
            targets,
            expires: Instant::now() + Duration::from_secs(60),
        })
    }

    fn apply(self, tasks: &mut [Trial], c: &Control) -> Result<usize> {
        require(self.expires > Instant::now() && Self::review(tasks)?.targets == self.targets)?;
        let mut completed = 0;
        for t in tasks {
            if !c.tick(0) {
                break;
            }
            require(self.expires > Instant::now())?;
            t.move_one(false, c)?;
            completed += 1;
        }
        Ok(completed)
    }
}

#[test]
fn batch_review() -> Result<()> {
    let mut tasks = [Trial::new()?, Trial::new()?];
    let c = Control::default();
    let old = Approval::review(&tasks)?;
    tasks.swap(0, 1);
    assert!(old.apply(&mut tasks, &c).is_err());
    let approved = Approval::review(&tasks)?;
    assert_eq!(approved.apply(&mut tasks, &c)?, 2);
    for t in &mut tasks {
        t.move_one(true, &c)?;
        assert_eq!(fs::read(t.root.join(SOURCE))?, DATA);
        assert_eq!(fs::read(t.root.join(KEEP))?, DATA);
    }
    Ok(())
}

#[test]
fn d06_revalidate_before_transfer() -> Result<()> {
    let mut t = Trial::new()?;
    let p = t.root.join(SOURCE);
    let time = fs::metadata(&p)?.modified()?;
    fs::rename(&p, t.root.join("work/original.txt"))?;
    let mut changed = fresh(&p)?;
    changed.write_all(&[9; DATA.len()])?;
    changed.set_modified(time)?;
    drop(changed);
    assert_eq!(fs::metadata(&p)?.modified()?, time);
    assert!(t.transfer_sim(&Control::default(), u64::MAX, 0).is_err());
    assert_eq!(fs::read(p)?, vec![9; DATA.len()]);
    assert_eq!(fs::read(t.root.join(KEEP))?, DATA);
    absent(&t.root.join(DEST))?;
    absent(&t.root.join(TEMP))
}

#[test]
fn s04_denied() -> Result<()> {
    let root = crate::check::sandbox();
    let dir = root.join("restricted");
    unsafe {
        let mut sd = null_mut();
        win(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(D;;0x1;;;OW)(A;;FA;;;OW)"),
            1,
            &mut sd,
            null_mut(),
        ))?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as _,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let ok = win(CreateDirectoryW(wide(&dir).as_ptr(), &sa));
        LocalFree(sd);
        ok?;
    }
    let (_, report) = collect(&vec![(root, Role::Target)]);
    fs::remove_dir(&dir)?;
    assert_eq!(
        report.issues.get("접근 거부"),
        Some(&1),
        "{}",
        report.summary()
    );
    Ok(())
}

#[test]
fn r06_reject_redirect() -> Result<()> {
    let mut t = Trial::new()?;
    let work = t.root.join("work");
    assert!(fs::rename(&work, t.root.join("detached")).is_err());
    // 부모 ID가 달라졌다는 관측값을 주입해 실행 직전에 한 번 더 검사한다.
    let d = t.dirs.iter_mut().find(|(p, _, _)| p == &work).unwrap();
    d.1.1[0] ^= 1;
    assert!(t.move_one(false, &Control::default()).is_err());
    assert_eq!(fs::read(t.root.join(SOURCE))?, DATA);
    absent(&t.root.join(DEST))
}

#[test]
fn r06_junction_after_review() -> Result<()> {
    let mut t = Trial::new()?;
    let work = t.root.join("work");
    let outside = t.root.join("unused");
    fs::create_dir(&outside)?;
    // 시험에서만 이름 변경 차단이 사라진 상황을 만든다. 검증용 원래 핸들과 ID는 유지한다.
    let pinned = t.dirs.iter_mut().find(|(p, _, _)| p == &work).unwrap();
    pinned.2 = open(&work, false)?;
    fs::rename(&work, t.root.join("preserved"))?;
    let status = std::process::Command::new("python")
        .args([
            "-I",
            "-c",
            "import _winapi,sys;_winapi.CreateJunction(sys.argv[1],sys.argv[2])",
        ])
        .arg(show(&outside))
        .arg(show(&work))
        .status()?;
    assert!(status.success());
    assert!(fs::symlink_metadata(&work)?.file_type().is_symlink() || check_dirs(&work).is_err());
    assert!(t.parents().is_err());
    assert!(t.move_one(false, &Control::default()).is_err());
    assert_eq!(fs::read(t.root.join("preserved/copy.txt"))?, DATA);
    assert_eq!(fs::read_dir(outside)?.count(), 0);
    absent(&t.root.join(DEST))?;
    fs::remove_dir(&work)?;
    Ok(())
}
