//! 고유한 로컬 시험 폴더에서만 실행하는 인수 시험.

use crate::{query::Query, scan::*};
use std::{fs, path::PathBuf};
pub fn sandbox() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lab");
    if let Err(e) = fs::create_dir(&d) {
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists)
    }
    check_dirs(&d).unwrap();
    // 두 시험이 같은 순간에 시작해도 이름이 겹치지 않게 한다.
    static TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let root = d.join(format!(
        "case-{}-{}-{}",
        std::process::id(),
        TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    local(&root).unwrap()
}

pub fn collect(rs: &Roots) -> (Rows, Report) {
    let mut rows = vec![];
    let rep = scan(rs, &Control::default(), |b, _| rows.extend(b));
    (rows, rep)
}

#[test]
fn s03_s04() {
    let p = sandbox();
    let a = p.join("강의");
    let b = p.join("강의2");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    let long = a.join("긴".repeat(150)).join("문자".repeat(65));
    fs::create_dir_all(&long).unwrap();
    let f = long.join("도커 😺.txt");
    fs::write(&f, "네트워크").unwrap();
    fs::write(b.join("비밀.txt"), "1").unwrap();
    let rs = vec![
        (p.clone(), Role::Target),
        (a.clone(), Role::Protect),
        (b, Role::Skip),
    ];
    let c = Control::default();
    c.cancel();
    assert_eq!(scan(&rs, &c, |_, _| panic!()).count, 0);
    let watch = Watch::start(&rs);
    let (rows, r) = collect(&rs);
    assert_eq!(r.count, 1);
    assert_eq!(rows[0].role, Role::Protect);
    assert!(Query::parse("ㄷㅋ modified:30d").unwrap().matches(&rows[0]));
    assert_eq!(rows[0].plain("워크", &Control::default()), Ok(true));
    fs::rename(&f, a.join("변경.txt")).unwrap();
    assert!(watch.changed());
    assert!(rows[0].reader().is_err());
    assert_eq!(collect(&rs).0[0].name, "변경.txt");
    for online in [0x400000, 0x40000, 0x1000] {
        assert!(blocked(online, || unreachable!()));
    }
    // 심볼릭 링크, 정션, 알 수 없는 표시는 막고 클라우드 파일 표시는 통과시킨다.
    for (tag, stop) in [
        (0xa000_000c, true),
        (0xa000_0003, true),
        (0, true),
        (0x9000_001a, false),
        (0x9000_601a, false),
    ] {
        assert_eq!(blocked(0x410, || tag), stop, "{tag:x}");
    }
    assert!(blocked(0x400400, || 0x9000_001a));
    assert!(local(std::path::Path::new(r"\\host\path")).is_err());
}

#[test]
#[ignore = "10만 건은 단독 실행"]
fn bench() {
    use std::io::Write;
    use std::time::Instant;
    let start = Instant::now();
    let rows: Rows = (0..100000)
        .map(|i| {
            let name = if i % 5 == 0 {
                "도커 네트워크"
            } else {
                "강의 노트"
            };
            let ext = if i % 7 == 0 { "txt" } else { "pdf" };
            std::sync::Arc::new(Entry::new(
                format!(r"C:\sample\{name} {i:05}.{ext}").into(),
                Meta {
                    size: i * 1024,
                    ..Default::default()
                },
                Role::Target,
            ))
        })
        .collect();
    println!(
        "INDEXED 100000 {:.3} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    std::io::stdout().flush().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(400));
    let mut times = vec![];
    let mut full = vec![];
    let rows = std::sync::Arc::new(rows);
    for _ in 0..12 {
        for s in [
            "ㄷㅋ",
            "강",
            "ext:txt",
            "도커 네트워크",
            "99999",
            "없는자료",
            "size:>50MiB",
            "*.pdf",
        ] {
            let start = Instant::now();
            let q = Query::parse(s).unwrap();
            let page: Vec<_> = rows
                .iter()
                .enumerate()
                .filter(|(_, r)| q.matches(r))
                .take(50)
                .map(|(i, _)| i)
                .collect();
            std::hint::black_box(page);
            times.push(start.elapsed().as_micros());
            let v = crate::model::View {
                text: s.into(),
                col: -1,
                mode: 10,
                ..Default::default()
            };
            let start = Instant::now();
            let result =
                crate::model::render(rows.clone(), &Report::default(), &v, &Control::default())
                    .unwrap();
            full.push(start.elapsed().as_micros());
            std::hint::black_box(result);
        }
    }
    for (name, t) in [("first50", &mut times), ("all", &mut full)] {
        t.sort();
        println!(
            "{} {} p50={} p95={} max={} us",
            name,
            t.len(),
            t[47],
            t[91],
            t[95]
        )
    }
}

#[test]
fn d03_attributes() {
    use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
    use windows_sys::Win32::System::{IO::DeviceIoControl, Ioctl::*};
    let root = sandbox();
    for (name, op, flag) in [
        ("a.txt", FSCTL_SET_COMPRESSION, 0x800),
        ("b.txt", FSCTL_SET_SPARSE, 0x200),
    ] {
        let path = root.join(name);
        let f = fs::File::create_new(&path).unwrap();
        let mut n = 0;
        let compress = 1u16;
        let (data, len) = if op == FSCTL_SET_SPARSE {
            (std::ptr::null(), 0)
        } else {
            ((&compress as *const u16).cast(), 2)
        };
        let ok = unsafe {
            DeviceIoControl(
                f.as_raw_handle(),
                op,
                data,
                len,
                std::ptr::null_mut(),
                0,
                &mut n,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(ok, 0, "{}", std::io::Error::last_os_error());
        f.set_len(1048576).unwrap();
        drop(f);
        assert_ne!(fs::metadata(path).unwrap().file_attributes() & flag, 0)
    }
    let (rows, _) = collect(&vec![(root, Role::Target)]);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| crate::plan::eligible(r).is_err()))
}

#[test]
fn d05_partial() {
    use crate::model::{View, render};
    let root = sandbox();
    let a = root.join("A");
    let b = root.join("B");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("1"), "123").unwrap();
    fs::write(b.join("1"), "234").unwrap();
    fs::write(a.join("2"), "hi").unwrap();
    fs::write(b.join("3"), "hi").unwrap();
    fs::write(a.join("4"), "unique").unwrap();
    fs::write(b.join(".env"), "private").unwrap();
    let v = View {
        mode: 12,
        col: -1,
        roots: vec![(a, Role::Target), (b, Role::Protect)],
        ..Default::default()
    };
    let (rows, r) = collect(&v.roots);
    let p = render(std::sync::Arc::new(rows), &r, &v, &Control::default()).unwrap();
    assert_eq!(
        p.items.iter().map(|l| l.kind.as_str()).collect::<Vec<_>>(),
        [
            "같은 경로 · 다름",
            "다른 경로 · 같음",
            "다른 경로 · 같음",
            "미확인"
        ]
    );
}

#[test]
fn s03_reconcile() {
    let root = sandbox();
    let roots = vec![(root.clone(), Role::Target)];
    let f = root.join("변경.txt");
    fs::write(&f, b"abcd").unwrap();
    let watch = Watch::start(&roots);
    let report = scan(&roots, &Control::default(), |batch, _| {
        if !batch.is_empty() {
            fs::rename(&f, root.join("새 이름.txt")).unwrap()
        }
    });
    assert_eq!(report.count, 1);
    assert!(watch.changed());
    drop(watch);
    fs::write(root.join("앱 종료 중.txt"), "x").unwrap();
    assert_eq!(collect(&roots).0.len(), 2);
    let (_, report) = collect(&roots);
    assert!(report.valid());
    fs::rename(&root, root.with_extension("moved")).unwrap();
    assert!(!report.valid())
}

#[test]
fn d03_writer_and_replacement() {
    use std::io::Read;
    let root = sandbox();
    let p = root.join("data.txt");
    fs::write(&p, vec![1; 32768]).unwrap();
    let (rows, _) = collect(&vec![(root, Role::Target)]);
    let mut reader = rows[0].reader().unwrap();
    let mut head = [0; 4096];
    reader.read_exact(&mut head).unwrap();
    assert!(fs::OpenOptions::new().write(true).open(&p).is_err());
    assert!(fs::rename(&p, p.with_extension("old")).is_err());
    drop(reader);
    fs::write(&p, vec![2; 32768]).unwrap();
    assert!(rows[0].reader().is_err());
}

#[test]
fn s03_delete_resync() {
    let root = sandbox();
    let roots = vec![(root.clone(), Role::Target)];
    let path = root.join("임시.txt");
    fs::write(&path, "삭제 시험").unwrap();
    let mut previous = None;
    scan(&roots, &Control::default(), |batch, _| {
        if let Some(r) = batch.first() {
            previous = Some(r.clone());
            fs::remove_file(&path).unwrap();
        }
    });
    assert!(previous.unwrap().reader().is_err());
    // 알림을 저장하지 않고 새 스냅샷으로 재구성한다.
    assert!(collect(&roots).0.is_empty());
    for i in 0..30 {
        fs::write(root.join(format!("{i}.txt")), "y").unwrap();
    }
    assert_eq!(collect(&roots).0.len(), 30);
}

#[test]
fn secrets_by_exact_name() {
    for name in [
        r"C:\u\.env",
        r"C:\u\.env.local",
        r"C:\u\server.pem",
        r"C:\u\보관.kdbx",
        r"C:\u\id_rsa",
        r"C:\u\id_ed25519.bak",
        r"C:\u\.ssh\config",
        r"C:\u\NPKI\yessign\signPri.key",
        r"C:\u\NPKI\yessign\signCert.der",
        r"C:\u\wallet.dat",
        r"C:\u\User Data\Default\History",
        r"C:\u\Login Data",
        r"C:\u\logins.json",
        r"C:\u\client_secret_1.json",
        r"C:\u\비밀번호.txt",
        r"C:\u\비밀번호 모음(2).xlsx",
        r"C:\u\my passwords.csv",
        r"C:\u\token.json",
        r"C:\u\API_KEY.txt",
        r"C:\u\복구 코드.md",
        r"C:\u\.git-credentials",
    ] {
        assert!(secret(std::path::Path::new(name)), "{name}");
    }
    for name in [
        r"C:\u\keyboard.docx",
        r"C:\u\monkey.pdf",
        r"C:\u\chat 정리.hwp",
        r"C:\u\ChatGPT 수업.pptx",
        r"C:\u\history of docker.docx",
        r"C:\u\login 화면 설계.pptx",
        r"C:\u\profile 사진.png",
        r"C:\u\대화 연습.txt",
        r"C:\u\인증 시험 안내.pdf",
        r"C:\u\비밀번호 공격 실습.pptx",
        r"C:\u\private 네트워크.docx",
        r"C:\u\id_rsa.pub",
        r"C:\u\tokenizer.md",
    ] {
        assert!(!secret(std::path::Path::new(name)), "{name}");
    }
}

thread_local! {pub static EVALUATING:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
#[test]
#[ignore = "tools/scenes.ps1 생성 후 영상 포함 실행 파일로 독립 실행"]
fn accuracy08() {
    use std::sync::Arc;
    let lab = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lab");
    let root = PathBuf::from(fs::read_to_string(lab.join("corpus")).unwrap().trim());
    assert_eq!(root.parent(), Some(lab.as_path()));
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("scenes-")
    );
    check_dirs(&root).unwrap();
    let (rows, rep) = collect(&vec![(local(&root).unwrap(), Role::Target)]);
    assert_eq!(rows.len(), 1123);
    assert!(rep.issues.is_empty());
    let rows = Arc::new(rows);
    let mut pairs = String::new();
    EVALUATING.set(true);
    for mode in [95, 96] {
        let v = crate::model::View {
            mode,
            col: -1,
            ..Default::default()
        };
        let start = std::time::Instant::now();
        let p = crate::model::render(rows.clone(), &rep, &v, &Control::default()).unwrap();
        println!("{} · {:?}", p.summary, start.elapsed());
        for pair in
            p.items.as_chunks::<2>().0.iter().take_while(|p| {
                p[0].kind.starts_with("후보 ") || p[0].kind.starts_with("교재 후보 ")
            })
        {
            assert_eq!(pair[0].kind, pair[1].kind);
            pairs.push_str(&format!(
                "{}\t{}\n",
                p.file(&pair[0]).unwrap().name,
                p.file(&pair[1]).unwrap().name
            ))
        }
        for line in p.items.iter().filter(|l| {
            p.file(l).unwrap().name.starts_with("large-") && !l.kind.starts_with("후보 ")
        }) {
            println!("{}", line.detail.lines().next().unwrap())
        }
    }
    EVALUATING.set(false);
    fs::write(lab.join("pairs.tsv"), pairs).unwrap();
}

#[test]
fn f03_f12_policy() {
    let dir = sandbox();
    let a = dir.join("수업");
    let b = dir.join("보호");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("한글.md"), b"#test").unwrap();
    fs::hard_link(a.join("한글.md"), b.join("link.md")).unwrap();
    let mut roots = vec![(dir.clone(), Role::Target), (b.clone(), Role::Protect)];
    let (rows, _) = collect(&roots);
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|r| r.role == Role::Protect && crate::plan::eligible(r).is_err())
    );
    roots.push((b, Role::Skip));
    let (rows, rep) = collect(&roots);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].sensitive());
    let p = crate::model::render(
        std::sync::Arc::new(rows),
        &rep,
        &crate::model::View {
            mode: 83,
            roots,
            ..Default::default()
        },
        &Control::default(),
    )
    .unwrap();
    assert_eq!(p.len(), 0);
}
#[test]
fn f08_cancel_full_channel() {
    use crate::model::*;
    let mut j = Jobs::default();
    for _ in 0..6 {
        assert!(j.tx.try_send((0, Event::Changed)).is_ok())
    }
    j.refresh(View {
        mode: 10,
        ..Default::default()
    });
    j.analyse(View {
        mode: 95,
        ..Default::default()
    });
    for _ in 0..50 {
        j.refresh(View {
            mode: 10,
            ..Default::default()
        });
    }
    j.stop();
    assert!(!j.waiting());
    assert!(!j.analysing && j.recent.is_none());
    let start = std::time::Instant::now();
    j.close();
    assert!(start.elapsed().as_millis() < 250);
}

#[test]
fn f07_reused_root_before_scan() {
    use crate::model::*;
    let root = local(&sandbox()).unwrap();
    fs::write(root.join("재연결.txt"), "hello").unwrap();
    let roots = vec![(root, Role::Target)];
    let (_, mut rep) = collect(&roots);
    rep.ids[0].1.0 ^= 1;
    let mut j = Jobs::default();
    j.start(roots, rep);
    let (_, ev) =
        j.rx.recv_timeout(std::time::Duration::from_secs(3))
            .unwrap();
    assert!(matches!(ev, Event::Offline));
    assert!(j.rows.is_empty());
    j.close();
}
