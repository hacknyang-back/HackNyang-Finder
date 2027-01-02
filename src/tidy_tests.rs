use super::*;
use crate::{check::sandbox, find::now};
use std::fs;

fn put(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap()
}
fn setup() -> (PathBuf, PathBuf) {
    let base = plain(&sandbox());
    let d = base.join("다운로드");
    fs::create_dir(&d).unwrap();
    (base, d)
}
fn look_at(d: &Path, outside: &[&Path]) -> Draft {
    let sv = survey(d, &|| true).unwrap();
    let mut all = List::default();
    for o in outside {
        all.put(list(o, &mut Skipped::default()).unwrap().0);
    }
    same(&sv, &all, now(), &Control::default(), &mut |_, _| ()).unwrap()
}
fn pairs(d: &Draft) -> Vec<(String, String, String)> {
    let n = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
    let mut v = d
        .plan
        .moves
        .iter()
        .map(|m| (n(&m.from), n(&m.keep.as_ref().unwrap().0), m.note.clone()))
        .collect::<Vec<_>>();
    v.sort();
    v
}

#[test]
fn keeps_one_and_says_why() {
    let (base, d) = setup();
    for n in ["과제(1).hwp", "과제.hwp", "과제 - 복사본.hwp"] {
        put(&d.join(n), "같은 과제");
    }
    put(&d.join("첫째.txt"), "순서");
    std::thread::sleep(std::time::Duration::from_millis(30));
    put(&d.join("둘.txt"), "순서");
    let doc = base.join("문서");
    put(&doc.join("보고서(2).pdf"), "밖에도 있음");
    put(&d.join("보고서.pdf"), "밖에도 있음");
    // 크기만 같은 것, 확장자만 다른 것, 빈 것은 같다고 하지 않는다.
    put(&d.join("가.txt"), "1234");
    put(&d.join("나.txt"), "4321");
    put(&d.join("과제.bak2"), "같은 과제");
    put(&d.join("빈1.txt"), "");
    put(&d.join("빈2.txt"), "");
    let got = look_at(&d, &[&doc]);
    let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(
        pairs(&got),
        [
            s(
                "과제 - 복사본.hwp",
                "과제.hwp",
                "이름에 복사한 표시가 없어서"
            ),
            s("과제(1).hwp", "과제.hwp", "이름에 복사한 표시가 없어서"),
            s("둘.txt", "첫째.txt", "먼저 생겨서"),
            s("보고서.pdf", "보고서(2).pdf", "정리할 폴더 밖에 있어서"),
        ]
    );
    // 둘 다 밖에 있으면 아무것도 하지 않는다.
    fs::remove_file(d.join("보고서.pdf")).unwrap();
    put(&doc.join("보고서.pdf"), "밖에도 있음");
    assert_eq!(pairs(&look_at(&d, &[&doc])).len(), 3);
}

#[test]
fn programs_and_projects_are_left_alone() {
    let (_, d) = setup();
    for n in [
        "프로그램/그림/a.png",
        "프로그램/b.png",
        "숙제/a.png",
        "a.png",
    ] {
        put(&d.join(n), "그림인 척");
    }
    put(&d.join("프로그램/run.exe"), "x");
    put(&d.join("저장소/.git/HEAD"), "x");
    put(&d.join("저장소/a.png"), "그림인 척");
    put(&d.join("key/id_rsa"), "열쇠");
    put(&d.join("id_rsa"), "열쇠");
    let sv = survey(&d, &|| true).unwrap();
    assert_eq!(sv.shut, 2);
    let got = look_at(&d, &[]);
    assert_eq!(got.plan.moves.len(), 1);
    assert!(
        got.plan.moves[0].from.ends_with("숙제/a.png") || got.plan.moves[0].from.ends_with("a.png")
    );
    assert_eq!(got.left.get(&Why::Secret), Some(&2));
    assert!(allow(&d).is_ok());
    assert!(allow(&d.join("저장소")).is_err());
    assert!(allow(Path::new("C:\\")).is_err());
    assert!(allow(Path::new("C:\\Windows")).is_err());
    assert!(allow(&PathBuf::from(std::env::var_os("USERPROFILE").unwrap())).is_err());
}

#[test]
fn kinds_only_touch_loose_files() {
    let (_, d) = setup();
    for n in [
        "가.hwp",
        "나.png",
        "다.mp4",
        "다.srt",
        "라.zip",
        "마.exe",
        "노래.mp3",
        "모름.xyz",
        "강의.html",
        "강의_files/a.css",
        "이미/든 것.pdf",
        "겹침.pdf",
        "문서/겹침.pdf",
        "홀로.srt",
    ] {
        put(&d.join(n), n);
    }
    let sv = survey(&d, &|| true).unwrap();
    let got = kinds(&sv, now(), &Control::default()).unwrap();
    let mut v = got
        .plan
        .moves
        .iter()
        .map(|m| {
            m.to.strip_prefix(&d)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect::<Vec<_>>();
    v.sort();
    assert_eq!(
        v,
        [
            "그림/나.png",
            "묶음과 설치 파일/라.zip",
            "묶음과 설치 파일/마.exe",
            "문서/가.hwp",
            "영상/다.mp4",
            "영상/다.srt"
        ]
    );
    assert_eq!(got.left[&Why::Taken], 1);
    assert_eq!(got.left[&Why::Page], 1);
}

#[test]
fn old_setups_wait_ninety_days() {
    let (_, d) = setup();
    for n in ["새 설치.exe", "안/깊음.exe"] {
        put(&d.join(n), n);
    }
    let sv = survey(&d, &|| true).unwrap();
    let c = Control::default();
    assert!(setups(&sv, now(), &c).unwrap().plan.moves.is_empty());
    let later = now() + 92 * 86400 * TICKS;
    let got = setups(&sv, later, &c).unwrap();
    assert_eq!(got.plan.moves.len(), 1);
    assert!(got.plan.moves[0].note.starts_with("91일"));
}

#[test]
fn copy_marks() {
    for (n, yes) in [
        ("과제(3).hwp", true),
        ("과제 (12).hwp", true),
        ("과제 - 복사본.hwp", true),
        ("report - Copy.docx", true),
        ("2026 (최종).hwp", false),
        ("계획(2026).hwp", false),
        ("과제.hwp", false),
    ] {
        assert_eq!(copied(Path::new(n)), yes, "{n}");
    }
}
