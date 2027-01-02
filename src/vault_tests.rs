use super::*;
use crate::{check::sandbox, list::plain};

/// 경로와 내용, 시각까지 한 번에 견준다.
pub fn snapshot(root: &Path) -> BTreeMap<PathBuf, (u64, i64, Digest)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_owned()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            let rel = p.strip_prefix(root).unwrap().to_owned();
            if p.is_dir() {
                out.insert(rel, (0, 0, [0; 32]));
                stack.push(p)
            } else {
                let mut f = File::open(&p).unwrap();
                let m = meta(&f).unwrap();
                let h = hash(&mut f, &Control::default()).unwrap();
                out.insert(rel, (m.size, m.modified, h));
            }
        }
    }
    out
}
struct Case {
    root: PathBuf,
    store: PathBuf,
    seal: Seal,
}
fn case() -> Case {
    let base = plain(&sandbox());
    let root = base.join("곳");
    fs::create_dir_all(root.join("받은 것/안")).unwrap();
    let store = base.join("저장");
    crate::seal::folder(&store).unwrap();
    let seal = Seal::open(&store).unwrap().0;
    Case {
        root,
        store: store.join("tidy"),
        seal,
    }
}
impl Case {
    fn write(&self, name: &str, text: &str) -> PathBuf {
        let p = self.root.join(name.replace('/', "\\"));
        fs::write(&p, text).unwrap();
        p
    }
    fn mark(&self, p: &Path) -> Mark {
        Mark::of(&fit(&look(p).unwrap()).unwrap())
    }
    fn room(&self) -> PathBuf {
        self.root.join(crate::list::VAULT).join("이번")
    }
    /// `keep`가 있으면 똑같은 파일로, 없으면 설치 파일로 치운다.
    fn plan(&self, names: &[&str], keep: Option<&Path>) -> Plan {
        Plan {
            card: if keep.is_some() { 0 } else { 2 },
            dir: self.root.join("받은 것"),
            at: 0,
            room: Some(self.room()),
            moves: names
                .iter()
                .map(|n| {
                    let n = &n.replace('/', "\\");
                    let from = self.root.join("받은 것").join(n);
                    let mark = self.mark(&from);
                    Move {
                        to: self.room().join(n),
                        print: print(&mut look(&from).unwrap(), mark.size).unwrap(),
                        from,
                        mark,
                        keep: keep.map(|k| (k.to_owned(), self.mark(k))),
                        note: "시험".into(),
                    }
                })
                .collect(),
        }
    }
    fn work(&self, p: Plan) -> Work<'_> {
        Work::new(&self.store, &self.seal, p).unwrap()
    }
}
fn quiet(_: usize, _: usize) {}

#[test]
fn moves_and_undoes_exactly() {
    let c = case();
    let keep = c.write("받은 것/과제.hwp", "같은 내용");
    for n in ["받은 것/과제(1).hwp", "받은 것/안/과제.hwp"] {
        c.write(n, "같은 내용");
    }
    // 인터넷에서 받은 표시는 함께 옮기고 되돌아온다.
    let zone = c.root.join("받은 것\\과제(1).hwp:Zone.Identifier");
    fs::write(&zone, "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    let before = snapshot(&c.root);
    let mut w = c.work(c.plan(&["과제(1).hwp", "안/과제.hwp"], Some(&keep)));
    w.run(&Control::default(), &mut quiet).unwrap();
    assert_eq!(w.job.moved(), 2);
    assert!(keep.exists() && !c.root.join("받은 것\\과제(1).hwp").exists());
    assert!(c.room().join("안\\과제.hwp").exists());
    let (past_, bad) = past(&c.store, &c.seal);
    assert!(bad == 0 && past_.len() == 1 && past_[0].moved() == 2 && !past_[0].stuck());
    w.undo(&Control::default(), &mut quiet).unwrap();
    drop(w);
    assert_eq!(snapshot(&c.root), before);
    assert!(fs::read_to_string(&zone).unwrap().contains("ZoneId=3"));
    assert_eq!(past(&c.store, &c.seal).0[0].count(|s| s == Step::Back), 2);
    // 기록에는 파일 이름이 그대로 보이지 않는다.
    for e in fs::read_dir(&c.store).unwrap() {
        let raw = fs::read(e.unwrap().path()).unwrap();
        assert!(!raw.windows(6).any(|w| w == "과제".as_bytes()));
    }
}

#[test]
fn skips_what_is_not_safe() {
    let c = case();
    let keep = c.write("남김.txt", "내용");
    let names = [
        "바뀜.txt",
        "열림.txt",
        "링크.txt",
        "숨음.txt",
        "읽기.txt",
        "겹침.txt",
        "없음.txt",
        "보통.txt",
    ];
    for n in names {
        c.write(&format!("받은 것/{n}"), "내용");
    }
    let plan = c.plan(&names, Some(&keep));
    let at = |n: &str| c.root.join("받은 것").join(n);
    fs::write(at("바뀜.txt"), "새것").unwrap();
    let busy = OpenOptions::new().write(true).open(at("열림.txt")).unwrap();
    fs::hard_link(at("링크.txt"), c.root.join("다른 이름.txt")).unwrap();
    fs::write(c.root.join("받은 것\\숨음.txt:비밀"), "숨은 글").unwrap();
    let mut ro = fs::metadata(at("읽기.txt")).unwrap().permissions();
    ro.set_readonly(true);
    fs::set_permissions(at("읽기.txt"), ro).unwrap();
    fs::create_dir_all(c.room()).unwrap();
    fs::write(c.room().join("겹침.txt"), "먼저 있던 것").unwrap();
    fs::remove_file(at("없음.txt")).unwrap();
    let mut w = c.work(plan);
    w.run(&Control::default(), &mut quiet).unwrap();
    use Step::Skip;
    assert_eq!(
        w.job.steps,
        [
            Skip(Why::Changed),
            Skip(Why::Open),
            Skip(Why::Links),
            // 추가 내용을 쓰면 수정 시각도 바뀐다. 어느 이유로든 옮기지 않는다.
            w.job.steps[3],
            Skip(Why::ReadOnly),
            Skip(Why::Taken),
            Skip(Why::Gone),
            Step::Moved
        ]
    );
    assert!(matches!(w.job.steps[3], Skip(Why::Streams | Why::Changed)));
    assert_eq!(
        fs::read_to_string(c.room().join("겹침.txt")).unwrap(),
        "먼저 있던 것"
    );
    assert_eq!(fs::read_to_string(at("겹침.txt")).unwrap(), "내용");
    drop(busy);
}

#[test]
fn never_moves_the_last_copy() {
    let c = case();
    let keep = c.write("남김.txt", "같음");
    c.write("받은 것/가.txt", "같음");
    c.write("받은 것/나.txt", "같음");
    let plan = c.plan(&["가.txt", "나.txt"], Some(&keep));
    let before = Mark::of(&meta(&look(&keep).unwrap()).unwrap());
    // 크기와 시각이 같아도 남길 파일의 내용이 달라졌으면 옮기지 않는다.
    fs::write(&keep, "다름").unwrap();
    let f = OpenOptions::new().write(true).open(&keep).unwrap();
    let info = FILE_BASIC_INFO {
        CreationTime: before.created,
        LastWriteTime: before.modified,
        ..Default::default()
    };
    unsafe {
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileBasicInfo,
            (&raw const info).cast(),
            size_of::<FILE_BASIC_INFO>() as _,
        );
    }
    drop(f);
    let mut w = c.work(plan.clone());
    w.run(&Control::default(), &mut quiet).unwrap();
    assert_eq!(w.job.steps, [Step::Skip(Why::Changed); 2]);
    w.drop_if_nothing();
    assert!(past(&c.store, &c.seal).0.is_empty());
    fs::remove_file(&keep).unwrap();
    let mut w = c.work(plan);
    w.run(&Control::default(), &mut quiet).unwrap();
    assert_eq!(w.job.steps, [Step::Skip(Why::Keep); 2]);
}

#[test]
fn undo_keeps_what_came_later() {
    let c = case();
    for n in ["가.exe", "나.exe", "안/다.exe"] {
        c.write(&format!("받은 것/{n}"), n);
    }
    let mut w = c.work(c.plan(&["가.exe", "나.exe", "안/다.exe"], None));
    w.run(&Control::default(), &mut quiet).unwrap();
    assert_eq!(w.job.moved(), 3);
    c.write("받은 것/가.exe", "그 뒤에 생긴 것");
    fs::remove_dir(c.root.join("받은 것\\안")).unwrap();
    w.undo(&Control::default(), &mut quiet).unwrap();
    assert_eq!(w.job.stays[&0], Why::Taken);
    assert_eq!(
        fs::read_to_string(c.root.join("받은 것\\가.exe")).unwrap(),
        "그 뒤에 생긴 것"
    );
    assert_eq!(
        fs::read_to_string(c.room().join("가.exe")).unwrap(),
        "가.exe"
    );
    // 없어진 폴더는 다시 만들어 되돌린다.
    assert!(c.root.join("받은 것\\안\\다.exe").exists());
    // 자리가 비면 다시 되돌릴 수 있다.
    fs::remove_file(c.root.join("받은 것\\가.exe")).unwrap();
    w.undo(&Control::default(), &mut quiet).unwrap();
    assert_eq!(w.job.count(|s| s == Step::Back), 3);
    assert!(!c.root.join(crate::list::VAULT).exists());
}

#[test]
fn folders_cannot_be_swapped() {
    let c = case();
    c.write("받은 것/안/가.txt", "안의 것");
    let plan = c.plan(&["안/가.txt"], None);
    // 계획을 세운 뒤 폴더를 링크로 바꿔치기한다.
    let (inner, away) = (c.root.join("받은 것\\안"), c.root.join("딴 곳"));
    fs::rename(&inner, &away).unwrap();
    let junction = |from: &Path, to: &Path| {
        let ok = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(from)
            .arg(to)
            .output()
            .unwrap();
        assert!(ok.status.success());
    };
    junction(&inner, &away);
    let mut w = c.work(plan);
    w.run(&Control::default(), &mut quiet).unwrap();
    assert_eq!(w.job.steps, [Step::Skip(Why::Folder)]);
    assert!(away.join("가.txt").exists());
    drop(w);
    fs::remove_dir(&inner).unwrap();
    // 보관함 자리에 링크가 있어도 따라가지 않는다.
    c.write("받은 것/나.txt", "나");
    junction(&c.root.join(crate::list::VAULT), &away);
    let mut w = c.work(c.plan(&["나.txt"], None));
    w.run(&Control::default(), &mut quiet).unwrap();
    assert_eq!(w.job.steps, [Step::Skip(Why::Folder)]);
    assert!(!away.join("이번").exists());
    fs::remove_dir(c.root.join(crate::list::VAULT)).unwrap();
}

#[test]
fn broken_journals_are_cut_not_trusted() {
    let c = case();
    for n in ["가.exe", "나.exe", "다.exe"] {
        c.write(&format!("받은 것/{n}"), n);
    }
    let before = snapshot(&c.root);
    let mut w = c.work(c.plan(&["가.exe", "나.exe", "다.exe"], None));
    w.run(&Control::default(), &mut quiet).unwrap();
    let stamp = w.job.stamp;
    drop(w);
    let path = file(&c.store, stamp);
    let whole = fs::read(&path).unwrap();
    let first = 4 + u32::from_le_bytes(whole[..4].try_into().unwrap()) as usize;
    // 어디에서 잘려도 실제로 옮긴 셋을 모두 알아보고 되돌린다.
    for cut in (first..whole.len()).step_by(37) {
        fs::write(&path, &whole[..cut]).unwrap();
        let mut j = read(&c.store, &c.seal, stamp).unwrap().unwrap();
        j.settle();
        assert_eq!(j.moved(), 3, "{cut}");
    }
    fs::write(&path, &whole[..first + 30]).unwrap();
    let mut w = Work::again(&c.store, &c.seal, stamp).unwrap();
    assert!(w.job.stuck());
    w.undo(&Control::default(), &mut quiet).unwrap();
    drop(w);
    // 만든 폴더의 기록이 잘렸으면 빈 폴더만 남을 수 있다. 파일은 모두 같다.
    let files = |m: BTreeMap<PathBuf, (u64, i64, Digest)>| {
        m.into_iter().filter(|x| x.1.0 > 0).collect::<Vec<_>>()
    };
    assert_eq!(files(snapshot(&c.root)), files(before));
    fs::write(&path, &whole[..first - 1]).unwrap();
    assert_eq!(past(&c.store, &c.seal).1, 1);
}

#[test]
fn recycle_bin_only() {
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), 2);
    }
    let c = case();
    let p = c.write("받은 것/휴지통 시험.exe", "파인더가 시험으로 만든 파일");
    let free = space(&p);

    // 휴지통보다 큰 파일은 먼저 거절한다. 실제로는 자리를 차지하지 않는 파일로 본다.
    let big = c.root.join("받은 것\\너무 큼.exe");
    let f = File::create(&big).unwrap();
    let mut n = 0;
    unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            f.as_raw_handle(),
            windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE,
            std::ptr::null(),
            0,
            null_mut(),
            0,
            &mut n,
            null_mut(),
        );
    }
    f.set_len(free.max(1 << 30) + (1 << 30)).unwrap();
    drop(f);
    assert_eq!(bin(&big), Err(Why::Bin));
    assert!(big.exists());
    if free > 1 << 20 {
        assert_eq!(bin(&p), Ok(()));
        assert!(!p.exists())
    } else {
        assert_eq!(bin(&p), Err(Why::Bin));
        assert!(p.exists())
    }
}

/// 파일은 옮겼는데 그 줄을 적기 전에 꺼진 경우. 이어서 끝낸 뒤의 기록도 실제와 같아야 한다.
#[test]
fn a_kill_between_move_and_record_is_remembered() {
    let c = case();
    for n in ["가.exe", "나.exe", "다.exe"] {
        c.write(&format!("받은 것/{n}"), n);
    }
    let mut w = c.work(c.plan(&["가.exe", "나.exe", "다.exe"], None));
    w.run(&Control::default(), &mut quiet).unwrap();
    let stamp = w.job.stamp;
    drop(w);
    let path = file(&c.store, stamp);
    let ran = fs::read(&path).unwrap();
    let ends = |raw: &[u8]| {
        let (mut v, mut at) = (vec![], 0);
        while at < raw.len() {
            at += 4 + u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
            v.push(at)
        }
        v
    };
    // 옮기기: 셋 다 옮겨졌는데 기록은 어디에서든 끊길 수 있다.
    for cut in &ends(&ran)[1..] {
        fs::write(&path, &ran[..*cut]).unwrap();
        let mut w = Work::again(&c.store, &c.seal, stamp).unwrap();
        w.run(&Control::default(), &mut quiet).unwrap();
        drop(w);
        let j = &past(&c.store, &c.seal).0[0];
        assert!(j.moved() == 3 && !j.stuck(), "{cut}");
    }
    fs::write(&path, &ran).unwrap();
    let mut w = Work::again(&c.store, &c.seal, stamp).unwrap();
    w.undo(&Control::default(), &mut quiet).unwrap();
    drop(w);
    // 되돌리기: 셋 다 제자리에 있는데 기록이 끊겼다.
    let back = fs::read(&path).unwrap();
    for cut in ends(&back).into_iter().filter(|n| *n > ran.len()) {
        fs::write(&path, &back[..cut]).unwrap();
        let mut w = Work::again(&c.store, &c.seal, stamp).unwrap();
        w.undo(&Control::default(), &mut quiet).unwrap();
        drop(w);
        let j = &past(&c.store, &c.seal).0[0];
        assert_eq!((j.moved(), j.count(|s| s == Step::Back)), (0, 3), "{cut}");
        assert!(!j.stuck());
    }
}

/// 드라이브가 없을 때는 아무것도 단정하지 않는다. 다시 연결하면 모두 되돌릴 수 있다.
#[test]
fn a_missing_drive_keeps_the_journal() {
    let c = case();
    for n in ["가.exe", "나.exe"] {
        c.write(&format!("받은 것/{n}"), n);
    }
    let before = snapshot(&c.root);
    let mut plan = c.plan(&["가.exe", "나.exe"], None);
    let mut w = c.work(plan.clone());
    w.run(&Control::default(), &mut quiet).unwrap();
    let real = w.job.stamp;
    drop(w);
    // 다른 디스크가 같은 글자로 꽂힌 셈이 되게 디스크 번호만 바꾼 계획.
    plan.moves.iter_mut().for_each(|m| m.mark.id.0 ^= 1);
    let other = Work::new(&c.store, &c.seal, plan.clone());
    assert!(other.is_err_and(|e| e.kind() == io::ErrorKind::NotConnected));
    assert_eq!(past(&c.store, &c.seal).0.len(), 1);
    // 계획만 디스크에 남고 전원이 나간 기록.
    let mut log = Log {
        f: File::create(file(&c.store, real + 1)).unwrap(),
        seal: &c.seal,
        stamp: real + 1,
        seq: 0,
    };
    log.add(&Note::Plan(plan)).unwrap();
    drop(log);
    let (jobs, _) = past(&c.store, &c.seal);
    let lost = jobs.iter().find(|j| j.stamp != real).unwrap();
    assert!(lost.off && lost.stuck() && lost.count(|s| s == Step::Wait) == 2);
    let size = fs::metadata(file(&c.store, lost.stamp)).unwrap().len();
    assert!(Work::again(&c.store, &c.seal, lost.stamp).is_err());
    assert_eq!(
        fs::metadata(file(&c.store, lost.stamp)).unwrap().len(),
        size
    );
    let mut w = Work::again(&c.store, &c.seal, real).unwrap();
    w.undo(&Control::default(), &mut quiet).unwrap();
    assert_eq!(snapshot(&c.root), before);
}

/// 건너뛰었다고 잘못 적혔어도 보관함에 있으면 다시 알아본다. 사라진 것은 있다고 하지 않는다.
#[test]
fn the_list_says_what_is_really_there() {
    let c = case();
    for n in ["가.exe", "나.exe", "다.exe"] {
        c.write(&format!("받은 것/{n}"), n);
    }
    let mut w = c.work(c.plan(&["가.exe", "나.exe", "다.exe"], None));
    w.run(&Control::default(), &mut quiet).unwrap();
    w.note(Note::Skip(0, Why::Folder)).unwrap();
    // 휴지통에서 보관함으로 복원한 것과 같은 모습.
    w.note(Note::Binned(1)).unwrap();
    drop(w);
    fs::remove_file(c.room().join("다.exe")).unwrap();
    let j = &past(&c.store, &c.seal).0[0];
    assert_eq!(j.steps, [Step::Moved, Step::Moved, Step::Away]);
    let stamp = j.stamp;
    let mut w = Work::again(&c.store, &c.seal, stamp).unwrap();
    w.undo(&Control::default(), &mut quiet).unwrap();
    assert_eq!(
        (w.job.count(|s| s == Step::Back), w.job.stays[&2]),
        (2, Why::Gone)
    );
}

/// 남긴 파일은 이름을 바꿔도 알아보고, 지웠으면 보관함의 마지막 하나를 비우지 않는다.
#[test]
fn the_last_copy_stays_in_the_vault() {
    let c = case();
    let keep = c.write("받은 것/과제.hwp", "같음");
    c.write("받은 것/과제(1).hwp", "같음");
    let id = c.mark(&keep).id;
    let mut w = c.work(c.plan(&["과제(1).hwp"], Some(&keep)));
    w.run(&Control::default(), &mut quiet).unwrap();
    let there = c.room().join("과제(1).hwp");
    let moved = c.root.join("받은 것\\안\\새 이름.hwp");
    fs::rename(&keep, &moved).unwrap();
    assert!(alive(&keep, id, &there));
    fs::remove_file(&moved).unwrap();
    assert!(!alive(&keep, id, &there));
    let left = w.empty(&Control::default(), &mut quiet).unwrap();
    assert_eq!(left, BTreeMap::from([(Why::Last, 1)]));
    assert!(there.exists());
}
