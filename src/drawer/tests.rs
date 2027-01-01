use super::*;
use crate::{
    check::{collect, sandbox},
    memory::{Record, load, save},
    model::View,
};
use std::{fs, process::Command};
fn suite(n: usize) -> (PathBuf, Desk, Arc<Rows>, View) {
    let root = sandbox();
    let input = root.join("교재");
    fs::create_dir(&input).unwrap();
    fs::create_dir(root.join("복사")).unwrap();
    for i in 0..n {
        fs::write(input.join(format!("{i}.txt")), format!("{i:03}")).unwrap()
    }
    let view = View {
        roots: vec![(input, Role::Target)],
        ..Default::default()
    };
    let (rows, report) = collect(&view.roots);
    let mut d = Desk {
        scope: Some(Scope::new(&view.roots, &report)),
        ..Default::default()
    };
    d.work
        .add(
            rows.iter()
                .map(|r| pick(r, "직접", &view.book).unwrap())
                .collect(),
        )
        .unwrap();
    (root, d, Arc::new(rows), view)
}
fn plan(dir: &Path, d: &Desk, rows: Arc<Rows>, v: &View) -> Plan {
    let result = prepare(
        d,
        v,
        rows,
        Some(dir.join("복사")),
        true,
        false,
        &Default::default(),
    )
    .unwrap();
    assert_eq!(result.blocked, 0);
    let mut plan = Arc::unwrap_or_clone(result.plan);
    plan.begin(d.scope.as_ref().unwrap()).unwrap();
    plan
}
fn run(p: &mut Plan, scope: &Scope) -> Result<()> {
    p.run(scope, &Default::default(), &Default::default())
}
#[test]
fn protected_restart() {
    const CHILD: &str = "FINDER08_TEST_RESTART";
    if let Some(path) = std::env::var_os(CHILD) {
        let dir = PathBuf::from(path);
        assert!(
            dir.starts_with(local(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lab")).unwrap())
        );
        let (r, _) = load(&dir).unwrap();
        assert_eq!(r.book.current().unwrap().name, "수업 모음");
        let draft = r.desk.work.current().unwrap();
        assert!(draft.favorite && draft.items.len() == 3);
        assert_eq!(draft.name, "다음 수업");
        assert!(r.book.tags[&draft.items[0].key].contains("즐겨찾기"));
        assert_eq!(r.list.unwrap().files.len(), 3);
        return;
    }
    let (root, mut d, rows, mut v) = suite(3);
    let dir = root.join("기억");
    let scope = d.scope.clone().unwrap();
    d.work.rename("다음 수업".into()).unwrap();
    d.work.edit().unwrap().favorite = true;
    v.book.named("수업 모음", None, &scope, 66).unwrap();
    v.book
        .tag(vec![Key::from(rows[0].as_ref())], "즐겨찾기", true)
        .unwrap();
    let mut r = Record::snapshot(scope, &v.book, &rows, true).unwrap();
    r.desk = d;
    let m = save(&dir, Some(&r), None).unwrap();
    drop(r);
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "drawer::tests::protected_restart"])
        .env(CHILD, &dir)
        .output()
        .unwrap();
    assert!(child.status.success() && String::from_utf8_lossy(&child.stdout).contains("1 passed"));
    save(&dir, None, m).unwrap();
    assert!(load(&dir).is_err());
}

#[test]
fn f05_interrupt_and_resume() {
    if let Ok(path) = std::env::var("FINDER08_TEST_CHILD") {
        let dir = PathBuf::from(path);
        assert!(
            dir.starts_with(local(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lab")).unwrap())
        );
        let (mut r, m) = load(&dir).unwrap();
        if std::env::var("FINDER08_TEST_BREAK").unwrap() == "memory" {
            r.desk.work.rename("다른 이름".into()).unwrap();
            save(&dir, Some(&r), Some(m)).unwrap();
        } else {
            run(r.desk.pending.as_mut().unwrap(), &r.scope).unwrap()
        }
        panic!("중단 지점 미도달")
    }
    for phase in ["memory", "1", "50", "99", "done"] {
        let (root, mut d, rows, v) = suite(100);
        let scope = d.scope.clone().unwrap();
        let mut record = Record::snapshot(scope.clone(), &v.book, &rows, false).unwrap();
        let dir = root.join("저장");
        let p = plan(&root, &d, rows, &v);
        d.pending = Some(p);
        record.desk = d;
        let m = save(&dir, Some(&record), None).unwrap().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "drawer::tests::f05_interrupt_and_resume",
                "--nocapture",
            ])
            .env("FINDER08_TEST_BREAK", phase)
            .env("FINDER08_TEST_CHILD", &dir)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(if phase == "memory" { 81 } else { 82 }));
        let (mut r, m2) = load(&dir).unwrap();
        assert_eq!(m, m2);
        assert!(!fs::read_dir(&dir).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("pending-")
        }));
        assert_eq!(r.desk.work.current().unwrap().name, "첫 서랍");
        let p = r.desk.pending.as_mut().unwrap();
        assert_eq!(p.output(true).exists(), phase == "done");
        run(p, &scope).unwrap();
        println!("{phase} 재사용 {} 복사 {}", p.reused, p.copied);
        assert_eq!(
            p.reused,
            phase
                .parse::<u64>()
                .unwrap_or(if phase == "done" { 100 } else { 0 })
                * 3
        );
        run(p, &scope).unwrap();
        assert_eq!((p.copied, p.reused), (0, 300));
        assert_eq!(fs::read_dir(root.join("복사")).unwrap().count(), 1);
        assert_eq!(
            fs::read_dir(p.output(true).join("자료01")).unwrap().count(),
            100
        );
        save(&dir, None, Some(m2)).unwrap();
        for i in 0..100 {
            assert_eq!(
                fs::read(p.output(true).join(format!("자료01\\{i}.txt"))).unwrap(),
                fs::read(root.join(format!("교재\\{i}.txt"))).unwrap()
            )
        }
    }
}
#[test]
fn f07_switch_or_edit() {
    let (root, d, rows, v) = suite(2);
    let mut p = plan(&root, &d, rows, &v);
    let mut scope = d.scope.unwrap();
    scope.ids[0].1.0 ^= 1;
    assert!(run(&mut p, &scope).is_err());
    scope.ids[0].1.0 ^= 1;
    p.parent_id.0 ^= 1;
    assert!(run(&mut p, &scope).is_err());
    p.parent_id.0 ^= 1;
    p.stage_id.as_mut().unwrap().0 ^= 1;
    assert!(run(&mut p, &scope).is_err());
    p.stage_id.as_mut().unwrap().0 ^= 1;
    let dest = p.output(false).join("자료01");
    fs::create_dir(&dest).unwrap();
    let file = dest.join("0.txt");
    fs::write(&file, "BAD").unwrap();
    assert!(run(&mut p, &scope).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"BAD");
    assert!(!p.output(true).exists());
    let (root, d, rows, v) = suite(2);
    let mut p = plan(&root, &d, rows, &v);
    fs::write(root.join("교재\\1.txt"), "BAD").unwrap();
    assert!(run(&mut p, d.scope.as_ref().unwrap()).is_err());
    assert!(!p.output(true).exists())
}

#[test]
#[ignore = "배포형 문서 자식 필요"]
fn f21_f26_multiple_baselines_and_dismissal() {
    crate::check::EVALUATING.set(true);
    let (root, desk, _, mut v) = suite(0);
    let folder = root.join("교재");
    for (i, name) in ["기준", "배포"].iter().enumerate() {
        fs::write(
            folder.join(format!("{name}.md")),
            format!("Linux permissions\nchmod 0644\nlisten 808{i}"),
        )
        .unwrap()
    }
    let (rows, rep) = collect(&v.roots);
    let keys = rows
        .iter()
        .map(|r| Key::from(r.as_ref()))
        .collect::<Vec<_>>();
    let s = desk.scope.unwrap();
    for i in 0..2 {
        v.book.named(["강의", "실습"][i], None, &s, 66).unwrap();
        v.book.mark(&s, keys.clone(), 69).unwrap();
        v.book.mark(&s, vec![keys[i].clone()], 72).unwrap();
    }
    assert_ne!(v.book.albums[0].cover, v.book.albums[1].cover);
    v.book.mark(&s, vec![keys[0].clone()], 72).unwrap();
    assert_eq!(v.book.albums[0].cover, v.book.albums[1].cover);
    let rows = Arc::new(rows);
    v.mode = 96;
    v.col = -1;
    let count = |v: &View| {
        crate::model::render(rows.clone(), &rep, v, &Default::default())
            .unwrap()
            .items
            .iter()
            .filter(|l| l.kind.contains("교재 후보"))
            .count()
    };
    assert_eq!(count(&v), 2);
    v.book.mark(&s, keys, 86).unwrap();
    let dir = root.join("저장");
    let record = Record::snapshot(s, &v.book, &rows, false).unwrap();
    save(&dir, Some(&record), None).unwrap();
    v.book = load(&dir).unwrap().0.book;
    assert_eq!(count(&v), 0);
    crate::check::EVALUATING.set(false);
}
#[test]
fn f24_instructor_and_missing_links() {
    let (root, mut d, _, v) = suite(0);
    let base = root.join("교재");
    fs::write(base.join("index.md"), "![그림](a.png)\n[교재](b.html)").unwrap();
    fs::write(base.join("a.png"), b"1").unwrap();
    fs::write(
        base.join("b.html"),
        "<a href='guide.txt'>더 보기</a><a href='https://invalid.invalid/'>주소</a>",
    )
    .unwrap();
    fs::write(base.join("guide.txt"), "제외").unwrap();
    let (rows, _) = collect(&v.roots);
    let rows = Arc::new(rows);
    let index = |name: &str| rows.iter().position(|r| r.name == name).unwrap();
    d.work
        .add(
            rows.iter()
                .map(|r| pick(r, "시연", &v.book).unwrap())
                .collect(),
        )
        .unwrap();
    let check =
        |d: &Desk| prepare(d, &v, rows.clone(), None, true, false, &Default::default()).unwrap();
    let guide = index("guide.txt");
    Arc::make_mut(&mut d.work.edit().unwrap().items[guide]).teacher = true;
    let review = check(&d);
    assert_eq!(review.blocked, 2);
    assert!(review.suggest.is_empty());
    Arc::make_mut(&mut d.work.edit().unwrap().items[guide]).omit = true;
    let review = check(&d);
    assert_eq!(review.blocked, 1);
    assert!(review.suggest.is_empty());
    assert!(
        review
            .page
            .items
            .iter()
            .any(|l| l.detail.contains("제외와 충돌"))
    );
    assert_eq!(
        review.plan.parts.iter().map(|p| p.unknown).sum::<usize>(),
        1
    );
}
#[test]
fn f05_changed_same_size_time_and_collision() {
    let (root, d, rows, v) = suite(1);
    let p = plan(&root, &d, rows, &v);
    let scope = d.scope.as_ref().unwrap();
    let mut t = p.clone();
    let f = &mut t.parts[0];
    Arc::make_mut(&mut f.pick).key.changed += 1;
    assert!(run(&mut t, scope).is_err());
    let mut t = p.clone();
    t.parts[0].sha[0] ^= 1;
    assert!(run(&mut t, scope).is_err());
    assert!(!p.output(true).exists());
    let mut t = p.clone();
    let mut other = t.parts[0].clone();
    other.rel = PathBuf::from(r"..\기존");
    t.parts.push(other);
    assert!(run(&mut t, scope).is_err());
    assert!(!root.join("기존").exists());
    let mut t = p.clone();
    fs::create_dir(p.output(true)).unwrap();
    fs::write(p.output(true).join("내 자료"), b"untouched").unwrap();
    assert!(run(&mut t, scope).is_err());
    assert_eq!(
        fs::read(p.output(true).join("내 자료")).unwrap(),
        b"untouched"
    );
}

#[test]
fn copy_check_never_repairs_or_runs() {
    let (root, mut d, rows, v) = suite(3);
    let mut p = plan(&root, &d, rows, &v);
    let scope = d.scope.as_ref().unwrap();
    run(&mut p, scope).unwrap();
    let check = || p.audit(scope, &Default::default(), &Default::default());
    fs::rename(root.join("교재\\0.txt"), root.join("교재\\바뀜.txt")).unwrap();
    check().unwrap();
    let base = p.output(true).join("자료01");
    fs::write(base.join("1.txt"), "xyz").unwrap();
    assert!(check().unwrap_err().contains("1.txt"));
    assert_eq!(fs::read(base.join("1.txt")).unwrap(), b"xyz");
    fs::rename(base.join("1.txt"), root.join("사본 옮김.txt")).unwrap();
    assert!(check().unwrap_err().contains("1.txt"));
    assert!(!base.join("1.txt").exists());
    fs::write(base.join("1.txt"), "001").unwrap();
    fs::write(base.join("외부.cmd"), "extra").unwrap();
    assert!(check().is_err());
    d.editions.push(Arc::new(p));
    assert!(d.edition("1판").is_ok() && d.edition("2").is_err());
}

#[test]
fn reconnect_retains_exclusions_and_never_merges() {
    let (root, mut d, _, v) = suite(3);
    let w = &mut d.work;
    let uid = w.current().unwrap().uid;
    let old = w.current().unwrap().items[0].key.clone();
    let existing = w.current().unwrap().items[1].clone();
    let slot = Arc::make_mut(&mut w.edit().unwrap().items[0]);
    slot.teacher = true;
    slot.omit = true;
    assert!(w.reconnect(uid, &old, &existing).is_err());
    let path = root.join("교재\\새이름.txt");
    fs::rename(&old.path, &path).unwrap();
    let (rows, _) = collect(&v.roots);
    let to = pick(
        rows.iter().find(|r| r.path == path).unwrap(),
        "선택",
        &v.book,
    )
    .unwrap();
    assert!(w.reconnect(uid + 1, &old, &to).is_err());
    w.reconnect(uid, &old, &to).unwrap();
    let slot = &w.current().unwrap().items[0];
    assert!(slot.teacher && slot.omit && slot.key.path == path);
    assert_eq!(w.current().unwrap().items.len(), 3);
}
