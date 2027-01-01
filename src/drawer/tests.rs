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
    let mut plan = result.plan;
    plan.begin(d.scope.as_ref().unwrap()).unwrap();
    plan
}
fn run(p: &mut Plan, scope: &Scope) -> Result<()> {
    p.run(scope, &Default::default(), &Default::default())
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
