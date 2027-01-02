//! 새 NTFS 폴더만 생성한다. 기존 파일과 이전 판은 열어서 대조만 한다.
use super::*;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    sync::atomic::Ordering,
};
use windows_sys::Win32::Storage::FileSystem::*;
const PATH: &str =
    "위치 또는 파일 이름을 확인할 수 없어요. 연결 없는 새 로컬 NTFS 폴더를 고르세요.";
const CHANGED: &str = "원본 변경 또는 연결 끊김 · 다시 검사한 뒤 새 판을 준비하세요.";
const TARGET: &str = "대상 변경·충돌 · 기존 파일은 그대로 두고 다른 새 폴더를 선택하세요.";
pub fn err(e: io::Error) -> String {
    format!("{e} · 연결·권한·공간을 확인하세요.")
}
fn require(ok: bool, why: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(why.into()) }
}
fn legal(p: &Path) -> bool {
    p.to_str().is_some_and(|s| {
        !s.is_empty()
            && s.split('\\').all(|part| {
                let base = part
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .trim_end()
                    .to_ascii_uppercase();
                !part.is_empty()
                    && !part.ends_with(['.', ' '])
                    && !part.contains(['/', ':', '?', '*', '<', '>', '"', '|'])
                    && !part.chars().any(|c| {
                        c.is_control()
                            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                    })
                    && !matches!(
                        base.as_str(),
                        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
                    )
                    && !["COM", "LPT"].iter().any(|prefix| {
                        base.strip_prefix(prefix).is_some_and(|s| {
                            s.chars().count() == 1 && s.chars().all(char::is_numeric)
                        })
                    })
            })
    })
}
fn pin(p: &Path, rename: bool) -> Result<File> {
    let f = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES | if rename { DELETE } else { 0 })
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_NO_RECALL,
        )
        .open(p)
        .map_err(err)?;
    require(
        meta(&f).map_err(err)?.attrs & FILE_ATTRIBUTE_DIRECTORY != 0,
        PATH,
    )?;
    Ok(f)
}
fn lock(p: &Path) -> Result<Vec<File>> {
    require(
        local(p).map_err(err)? == p && !excluded(p) && p.to_str().is_some(),
        PATH,
    )?;
    let mut v = vec![];
    for a in p.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if let Some(name) = a.file_name() {
            require(legal(Path::new(name)), PATH)?
        }
        v.push(pin(a, false)?)
    }
    Ok(v)
}
pub fn validated(scope: &Scope) -> Result<Roots> {
    require(
        !scope.ids.is_empty()
            && Report {
                ids: scope.ids.clone(),
                ..Default::default()
            }
            .valid(),
        AGAIN,
    )?;
    let roots = resolved(&scope.roots);
    require(
        roots
            .iter()
            .filter(|(_, r)| *r != Role::Skip)
            .map(|(p, _)| p)
            .eq(scope.ids.iter().map(|(p, _)| p)),
        AGAIN,
    )?;
    Ok(roots)
}
pub fn destination(parent: &Path, roots: &Roots) -> Result<(Id, Vec<File>)> {
    let pins = lock(parent)?;
    let f = pins.last().ok_or(PATH)?;
    require(
        crate::plan::ntfs(f)
            && !managed(parent)
            && parent.parent().is_some()
            && fs::canonicalize(parent).map_err(err)? == parent,
        PATH,
    )?;
    let upper = |p: &Path| PathBuf::from(show(p).to_uppercase());
    let p = upper(parent);
    require(
        !roots
            .iter()
            .any(|(r, _)| p.starts_with(upper(r)) || upper(r).starts_with(&p)),
        "검사 범위와 겹쳐요. 범위 밖 별도 폴더를 고르세요.",
    )?;
    Ok((meta(f).map_err(err)?.id, pins))
}
pub fn relative(p: &Path, roots: &Roots) -> Result<PathBuf> {
    require(
        role(p, roots) == Role::Target && !excluded(p) && !managed(p),
        PATH,
    )?;
    let (n, rel) = roots
        .iter()
        .enumerate()
        .filter_map(|(n, (r, role))| {
            p.strip_prefix(r)
                .ok()
                .filter(|_| *role == Role::Target)
                .map(|v| (n, v))
        })
        .max_by_key(|(_, rel)| rel.components().count())
        .ok_or(PATH)?;
    require(legal(rel), PATH)?;
    Ok(PathBuf::from(format!("자료{:02}", n + 1)).join(rel))
}
pub fn source(k: &Key) -> Result<(Vec<File>, File)> {
    let pins = lock(k.path.parent().ok_or(PATH)?)?;
    let f = open(&k.path, true).map_err(err)?;
    let m = meta(&f).map_err(err)?;
    let r = Entry::new(k.path.clone(), m, k.role);
    require(
        k.role == Role::Target
            && Key::from(&r) == *k
            && !r.sensitive()
            && m.links == 1
            && m.attrs
                & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_ENCRYPTED)
                == 0
            && crate::plan::ntfs(&f)
            && crate::plan::streams_ok(&f),
        CHANGED,
    )?;
    Ok((pins, f))
}
fn publish(f: &File, path: &Path) -> Result<()> {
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
        if SetFileInformationByHandle(
            f.as_raw_handle(),
            FileRenameInfo,
            raw.cast(),
            (buf.len() * 8) as _,
        ) == 0
        {
            return Err(err(io::Error::last_os_error()));
        }
    }
    Ok(())
}
fn content(f: &mut File, part: &Part, c: &Control, why: &str) -> Result<()> {
    let m = meta(f).map_err(err)?;
    require(
        m.size == part.pick.key.size && m.links == 1 && crate::plan::streams_ok(f),
        why,
    )?;
    f.rewind().map_err(err)?;
    require(
        hash(f, c).map_err(err)? == part.sha && meta(f).map_err(err)? == m,
        why,
    )
}
fn check_tree(dir: &Path, allowed: &HashSet<PathBuf>, c: &Control) -> Result<()> {
    let mut dirs = vec![PathBuf::new()];
    while let Some(sub) = dirs.pop() {
        let _pins = if sub.as_os_str().is_empty() {
            vec![]
        } else {
            pin_below(dir, &sub, false)?
        };
        for entry in fs::read_dir(dir.join(&sub)).map_err(err)? {
            let entry = entry.map_err(err)?;
            let path = sub.join(entry.file_name());
            require(allowed.contains(&path), TARGET)?;
            require(c.tick(0), "취소")?;
            let t = entry.file_type().map_err(err)?;
            if t.is_dir() {
                dirs.push(path)
            } else {
                require(t.is_file(), TARGET)?
            }
        }
    }
    Ok(())
}
fn pin_below(base: &Path, dir: &Path, create: bool) -> Result<Vec<File>> {
    let mut pins = vec![];
    let mut path = base.to_owned();
    for component in dir {
        path.push(component);
        if create && !path.try_exists().map_err(err)? {
            fs::create_dir(&path).map_err(err)?
        }
        pins.push(pin(&path, false)?);
    }
    Ok(pins)
}
pub(super) fn space(p: &Path, n: u64) -> Result<()> {
    let mut avail = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide(p).as_ptr(),
            &mut avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    require(
        ok != 0 && avail >= n,
        "여유 공간 부족 또는 확인 실패 · 공간을 확보하고 이어가세요.",
    )
}
fn copy_one(parent: &Path, src: &mut File, path: &Path, part: &Part, c: &Control) -> Result<()> {
    let tmp = parent.join(format!("파인더-복사중-{:x}.tmp", nonce()));
    let mut f = OpenOptions::new()
        .access_mode(
            windows_sys::Win32::Foundation::GENERIC_WRITE
                | windows_sys::Win32::Foundation::GENERIC_READ
                | DELETE,
        )
        .share_mode(0)
        .create_new(true)
        .open(&tmp)
        .map_err(err)?;
    let handle = f.as_raw_handle();
    let mark = |delete| -> Result<()> {
        let info = FILE_DISPOSITION_INFO { DeleteFile: delete };
        if unsafe {
            SetFileInformationByHandle(
                handle,
                FileDispositionInfo,
                (&info as *const FILE_DISPOSITION_INFO).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as _,
            )
        } == 0
        {
            return Err(err(io::Error::last_os_error()));
        }
        Ok(())
    };
    mark(true)?;
    src.rewind().map_err(err)?;
    let mut b = vec![0; 128 * 1024];
    loop {
        let n = src.read(&mut b).map_err(err)?;
        if n == 0 {
            break;
        }
        require(c.tick(n), "복사 취소")?;
        f.write_all(&b[..n]).map_err(err)?;
    }
    f.sync_all().map_err(err)?;
    mark(false)?;
    let result = content(&mut f, part, c, CHANGED).and_then(|_| publish(&f, path));
    if result.is_err() {
        let _ = mark(true);
    }
    result
}
impl Plan {
    fn verify_layout(&self, scope: &Scope) -> Result<Vec<File>> {
        let roots = validated(scope)?;
        let (id, pins) = destination(&self.parent, &roots)?;
        require(
            id == self.parent_id
                && !self.token.is_empty()
                && self.token.bytes().all(|x| x.is_ascii_hexdigit())
                && !self.parts.is_empty(),
            TARGET,
        )?;
        let mut paths = HashSet::new();
        let mut dirs = HashMap::new();
        for part in &self.parts {
            require(
                relative(&part.pick.key.path, &roots)? == part.rel
                    && !part.pick.omit
                    && !(self.student && (part.pick.teacher || teacher(&show(&part.rel))))
                    && paths.insert(&part.rel),
                PATH,
            )?;
            for a in part.rel.ancestors().filter(|p| p.file_name().is_some()) {
                require(
                    dirs.insert(show(a).to_uppercase(), a)
                        .is_none_or(|old| old == a),
                    TARGET,
                )?
            }
        }
        for p in &self.parts {
            let base = p.rel.parent().ok_or(PATH)?;
            for link in &p.links {
                require(
                    legal(link) && paths.contains(&base.join(link)),
                    "교재 연결이 빠졌어요. 다시 준비하세요.",
                )?
            }
        }
        Ok(pins)
    }
    // 확정 사본 검수는 원본 파일을 열거나 사본을 보충하지 않는다.
    pub fn audit(
        &self,
        scope: &Scope,
        c: &Control,
        progress: &std::sync::atomic::AtomicUsize,
    ) -> Result<()> {
        require(self.finished != 0 && self.verified != 0, TARGET)?;
        let _parents = self.verify_layout(scope)?;
        let base = self.output(true);
        let dir = pin(&base, false)?;
        require(Some(meta(&dir).map_err(err)?.id) == self.stage_id, TARGET)?;
        self.verify_copy(&base, c, progress, 0, scope)
    }
    fn verify_copy(
        &self,
        base: &Path,
        c: &Control,
        progress: &std::sync::atomic::AtomicUsize,
        offset: usize,
        scope: &Scope,
    ) -> Result<()> {
        let watch = Watch::start(&vec![(base.to_owned(), Role::Target)]);
        require(!watch.failed(), TARGET)?;
        check_tree(base, &self.allowed(), c)?;
        for (i, p) in self.parts.iter().enumerate() {
            let verify = || -> Result<()> {
                require(c.tick(0), "검수 취소")?;
                let _dirs = pin_below(base, p.rel.parent().ok_or(PATH)?, false)?;
                let mut file = open(&base.join(&p.rel), true).map_err(err)?;
                content(&mut file, p, c, TARGET)?;
                let (links, n) = references(&p.rel, &mut file, p.pick.key.size)?;
                require(
                    links == p.links && n == p.unknown,
                    "사본의 교재 참조가 달라졌어요.",
                )
            };
            verify().map_err(|e| format!("{} · {e}", show(&p.rel)))?;
            progress.store(offset + i + 1, Ordering::Relaxed);
        }
        require(c.tick(0), "확정 전 취소")?;
        validated(scope)?;
        require(!watch.changed() && !watch.failed(), TARGET)
    }
    fn allowed(&self) -> HashSet<PathBuf> {
        self.parts
            .iter()
            .flat_map(|x| x.rel.ancestors().map(Path::to_owned))
            .collect()
    }
    pub fn begin(&mut self, scope: &Scope) -> Result<()> {
        let _pins = self.verify_layout(scope)?;
        require(
            self.stage_id.is_none() && !self.output(true).try_exists().map_err(err)?,
            TARGET,
        )?;
        space(&self.parent, self.size())?;
        let path = self.output(false);
        fs::create_dir(&path).map_err(err)?;
        let dir = pin(&path, true)?;
        self.stage_id = Some(meta(&dir).map_err(err)?.id);
        self.started = now();
        Ok(())
    }
    pub fn run(
        &mut self,
        scope: &Scope,
        c: &Control,
        progress: &std::sync::atomic::AtomicUsize,
    ) -> Result<()> {
        let _parents = self.verify_layout(scope)?;
        let stage = self.output(false);
        let final_path = self.output(true);
        let complete = final_path.try_exists().map_err(err)?;
        require(complete != stage.try_exists().map_err(err)?, TARGET)?;
        let base = if complete { &final_path } else { &stage };
        let dir = pin(base, !complete)?;
        require(Some(meta(&dir).map_err(err)?.id) == self.stage_id, TARGET)?;
        check_tree(base, &self.allowed(), c)?;
        self.copied = 0;
        self.reused = 0;
        self.checked = 0;
        for (i, p) in self.parts.iter().enumerate() {
            require(c.tick(0), "복사 취소")?;
            let mut copy = || -> Result<()> {
                let key = &p.pick.key;
                let (_pins, mut src) = source(key)?;
                let before = meta(&src).map_err(err)?;
                let _dirs = pin_below(base, p.rel.parent().ok_or(PATH)?, !complete)?;
                let path = base.join(&p.rel);
                if path.try_exists().map_err(err)? {
                    content(&mut src, p, c, CHANGED)?;
                    content(&mut open(&path, true).map_err(err)?, p, c, TARGET)?;
                    self.reused += key.size;
                } else {
                    require(!complete, TARGET)?;
                    space(&self.parent, key.size)?;
                    copy_one(&self.parent, &mut src, &path, p, c)?;
                    self.copied += key.size;
                }
                require(meta(&src).map_err(err)? == before, CHANGED)?;
                Ok(())
            };
            copy().map_err(|e| format!("{} · {e}", show(&p.rel)))?;
            self.checked = i + 1;
            progress.store(i + 1, Ordering::Relaxed);
            #[cfg(test)]
            interrupt(&(i + 1).to_string());
        }
        self.verify_copy(base, c, progress, self.parts.len(), scope)?;
        if !complete {
            publish(&dir, &final_path)?
        }
        self.verified = now();
        #[cfg(test)]
        interrupt("done");
        self.finished = now();
        self.read = c.bytes.load(Ordering::Relaxed);
        Ok(())
    }
}
#[cfg(test)]
fn interrupt(point: &str) {
    if std::env::var("FINDER08_TEST_BREAK").as_deref() == Ok(point) {
        std::process::exit(82)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        assert!(
            super::space(&crate::check::sandbox(), u64::MAX)
                .unwrap_err()
                .contains("여유 공간 부족")
        );
        for p in [
            "CON.txt",
            "LPT².txt",
            r"..\x",
            r"a\NUL .txt",
            "a:b",
            "a.",
            "a ",
            r"C:\x",
            r"\\server",
            "x/y",
        ] {
            assert!(!legal(Path::new(p)))
        }
    }
}
