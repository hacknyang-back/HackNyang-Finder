use super::*;
use crate::{
    model::{Line, Page, View},
    query::fold,
    scan::{Control, Entry, Report, Rows},
    space::equal,
};
use std::{collections::BTreeMap, sync::Arc};

pub(super) fn supported(r: &Entry) -> bool {
    matches!(
        r.ext.as_str(),
        "hwpx" | "docx" | "pdf" | "hwp" | "txt" | "md" | "htm" | "html"
    )
}
fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn snippet(doc: &Document, key: &str) -> Option<String> {
    let mut prev = String::new();
    let mut found = None;
    for (_, s) in &doc.blocks {
        let s = squeeze(s);
        let mut start = 0;
        let mut iter = s.char_indices().peekable();
        while let Some((pos, ch)) = iter.next() {
            let end = pos + ch.len_utf8();
            if end < s.len()
                && !(matches!(ch, '.' | '!' | '?' | '。')
                    && iter.peek().is_some_and(|(_, next)| next.is_whitespace()))
            {
                continue;
            }
            let line = &s[start..end];
            start = end;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(hit) = found {
                return Some(format!(
                    "{hit} {}",
                    line.chars().take(150).collect::<String>()
                ));
            }
            let norm = fold(line);
            if let Some(offset) = norm.find(key) {
                let start = norm[..offset].chars().count().saturating_sub(96);
                let window = line
                    .chars()
                    .skip(start)
                    .take(250 + key.chars().count().min(180))
                    .collect::<String>();
                found = Some(format!("{prev} {window}").trim().to_owned());
            }
            prev = line
                .chars()
                .rev()
                .take(150)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
        }
    }
    found
}
fn base(r: &Entry) -> String {
    let stem = r.path.file_stem().unwrap_or_default().to_string_lossy();
    let mut s = fold(&stem);
    loop {
        let before = s.len();
        s = s.trim_end_matches([' ', '-', '_']).to_owned();
        for suffix in ["진짜최종", "최종", "수정", "복사본", "사본"] {
            if let Some(t) = s.strip_suffix(suffix) {
                s = t.into()
            }
        }
        if let Some((head, tail)) = s.rsplit_once('(')
            && tail
                .strip_suffix(')')
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        {
            s = head.into()
        }
        if let Some((head, tail)) = s.rsplit_once('v')
            && !tail.is_empty()
            && tail.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            s = head.into()
        }
        if s.len() == before {
            break;
        }
    }
    let tail = s.rsplit_once(['_', ' ']);
    if let Some((stem, date)) = tail {
        let digits = date.replace(['-', '.'], "");
        if digits.len() == 8 && digits.chars().all(|c| c.is_ascii_digit()) {
            s = stem.into()
        }
    }
    if s.is_empty() { r.name.clone() } else { s }
}
fn line(rows: &Rows, i: usize, kind: &str, detail: String) -> Line {
    Line {
        index: Some(i),
        size: rows[i].meta.size,
        kind: kind.into(),
        detail,
        ..Default::default()
    }
}
fn diff(a: &Document, b: &Document, relax: bool) -> String {
    let make = |d: &Document| {
        d.blocks
            .iter()
            .map(|(k, t)| {
                let v = if relax { squeeze(t) } else { t.clone() };
                if v.is_empty() { format!("<{k}>") } else { v }
            })
            .collect::<Vec<_>>()
    };
    let x = make(a);
    let y = make(b);
    let mut s = String::new();
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < x.len() || j < y.len() {
        if x.get(i) == y.get(j) {
            i += 1;
            j += 1;
            continue;
        }
        if n == 20 {
            s += "\r\n이후 차이 생략";
            break;
        }
        let mut add = i == x.len();
        let mut remove = j == y.len();
        if !add && !remove {
            add = y.get(j + 1) == x.get(i);
            remove = !add && x.get(i + 1) == y.get(j);
            for step in [3, 6, 9] {
                if !add && !remove {
                    add = y.get(j + step) == x.get(i);
                    remove = !add && x.get(i + step) == y.get(j)
                }
            }
        }
        let clip = |v: &str| v.chars().take(150).collect::<String>();
        if !add && !remove {
            let pos = x[i]
                .chars()
                .zip(y[j].chars())
                .take_while(|(a, b)| a == b)
                .count();
            let near = |t: &str| {
                t.chars()
                    .skip(pos.saturating_sub(28))
                    .take(64)
                    .collect::<String>()
            };
            s += &format!(
                "\r\n값이 바뀜 · A {} / B {} · {}번째 글자부터\r\n{} → {}",
                i + 1,
                j + 1,
                pos + 1,
                near(&x[i]),
                near(&y[j])
            );
            let nums = |v: &str| {
                v.split(|ch: char| !ch.is_ascii_digit())
                    .filter(|t| !t.is_empty())
                    .take(16)
                    .map(|t| t.chars().take(24).collect::<String>())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let (l, r) = (nums(&x[i]), nums(&y[j]));
            if l != r {
                s += &format!("\r\n숫자 변경  {l} → {r}")
            }
        }
        if !add {
            s += &format!("\r\n− A {}  {}", i + 1, clip(&x[i]));
            i += 1
        }
        if !remove {
            s += &format!("\r\n+ B {}  {}", j + 1, clip(&y[j]));
            j += 1
        }
        n += 1
    }
    s
}
fn compare(a: &Document, b: &Document, relax: bool) -> (&'static str, String) {
    let raw = a.blocks == b.blocks;
    let normalized = a.blocks.len() == b.blocks.len()
        && a.blocks
            .iter()
            .zip(&b.blocks)
            .all(|((ka, ta), (kb, tb))| ka == kb && squeeze(ta) == squeeze(tb));
    let state = if a.partial || b.partial || !a.has_text() || !b.has_text() {
        "비교 불가"
    } else if raw || relax && normalized {
        "본문만 일치"
    } else {
        "본문 차이"
    };
    let media = if a.assets != b.assets {
        "그림·첨부 다름"
    } else if a.assets.is_empty() {
        "그림·첨부 미확인 또는 없음"
    } else {
        "검사한 그림·첨부 지문 같음"
    };
    let yes = |v| if v { "같음" } else { "다름" };
    let mut why = format!(
        "원문 {} · 공백 완화 {}\r\n{media}\r\n서식·메모·쪽 배치 미확인\r\nA {}\r\nB {}\r\n두 파일 모두 유지",
        yes(raw),
        yes(normalized),
        a.scope,
        b.scope
    );
    if state == "본문 차이" {
        why += &diff(a, b, relax)
    }
    (state, why)
}

pub fn render(
    rows: Arc<Rows>,
    report: &Report,
    v: &View,
    c: &Control,
) -> std::result::Result<Page, String> {
    let mut ids: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| supported(r) && (v.selected.is_empty() || v.selected.contains(&r.path)))
        .map(|(i, _)| i)
        .collect();
    ids.sort_by(|&i, &j| rows[i].path.cmp(&rows[j].path));
    let mut p = Page {
        rows: rows.clone(),
        ..Default::default()
    };
    match v.mode {
        48 => {
            let key = fold(&squeeze(&v.content));
            if key.is_empty() || key.chars().count() > 256 {
                return Err("문서에서 찾을 글자를 1~256자로 입력하세요.".into());
            }
            let (mut hit, mut fail, mut miss) = (0, 0, 0);
            let mut snippets = 0;
            for &i in &ids {
                if !c.tick(0) {
                    return Err("취소".into());
                }
                let r = match worker::read(&rows[i], c) {
                    Ok(doc) => {
                        if let Some(s) = snippet(&doc, &key) {
                            hit += 1;
                            let detail = if snippets < 4 << 20 {
                                snippets += s.len();
                                format!("{s}\r\n\r\n{}", doc.scope)
                            } else {
                                "문맥 표시 한도 · 범위를 좁혀 다시 검색하세요.".into()
                            };
                            line(
                                &rows,
                                i,
                                if doc.partial {
                                    "부분 추출·발견"
                                } else {
                                    "찾음"
                                },
                                detail,
                            )
                        } else if doc.partial {
                            fail += 1;
                            line(&rows, i, "읽지 못함", doc.scope)
                        } else {
                            miss += 1;
                            line(
                                &rows,
                                i,
                                "찾는 글자가 없음",
                                format!("추출한 본문에서 미발견\r\n{}", doc.scope),
                            )
                        }
                    }
                    Err(e) => {
                        fail += 1;
                        line(&rows, i, "읽지 못함", e)
                    }
                };
                p.items.push(r);
            }
            p.items.sort_by_key(|l| match l.kind.as_str() {
                "읽지 못함" => 1,
                "찾는 글자가 없음" => 2,
                _ => 0,
            });
            p.summary = format!(
                "찾음 {hit} · 미발견 {miss} · 읽지 못함 {fail} · 선택한 폴더 전체 {}개 문서",
                ids.len()
            );
            p.note = format!(
                "{}\r\n\r\n행을 선택하면 앞뒤 문장과 검사 범위가 보입니다.\r\n",
                p.summary
            );
            if let Some(l) = p.items.first() {
                p.note += &format!("\r\n{}", l.detail)
            }
        }
        49 => {
            if ids.len() != 2 {
                return Err("문서 두 개를 Ctrl로 선택한 뒤 문서 비교를 누르세요.".into());
            }
            let (x, y) = (ids[0], ids[1]);
            let a = worker::read(&rows[x], c);
            if !c.tick(0) {
                return Err("취소".into());
            }
            let b = worker::read(&rows[y], c);
            let (state, detail) = match (&a, &b) {
                (Ok(a), Ok(b)) if !a.partial && !b.partial => match equal(&rows[x], &rows[y], c) {
                    Ok(true) => (
                        "내용 완전 일치",
                        "주 데이터 전체 바이트 일치 · 권한과 위치는 별도입니다.".into(),
                    ),
                    Ok(false) => compare(a, b, v.relax),
                    Err(_) => ("비교 불가", "파일 변경 또는 읽기 실패".into()),
                },
                _ => (
                    "비교 불가",
                    format!(
                        "A {}\r\nB {}",
                        a.map(|d| d.scope)
                            .unwrap_or_else(|e| format!("읽지 못함 · {e}")),
                        b.map(|d| d.scope)
                            .unwrap_or_else(|e| format!("읽지 못함 · {e}"))
                    ),
                ),
            };
            p.summary = format!(
                "{state} · {} · 문서 비교에서 자동 선별 안 함",
                if v.relax {
                    "공백 완화"
                } else {
                    "원문 기준"
                }
            );
            p.note = format!(
                "{state}\r\nA {}\r\nB {}\r\n\r\n{detail}",
                rows[x].name, rows[y].name
            );
            for (i, label) in [(x, "A"), (y, "B")] {
                p.items.push(line(
                    &rows,
                    i,
                    &format!("{label} · {state}"),
                    detail.clone(),
                ))
            }
        }
        50 => {
            let mut groups = BTreeMap::new();
            for i in ids {
                groups
                    .entry(base(&rows[i]))
                    .or_insert_with(Vec::new)
                    .push(i)
            }
            let mut n = 0;
            for (key, set) in groups.into_iter().filter(|(_, set)| set.len() > 1) {
                n += 1;
                for i in set {
                    p.items.push(line(
                        &rows,
                        i,
                        &format!("{n} · 관련 후보"),
                        format!("공통 이름 {key}\r\n동일 여부나 최신 버전을 보증하지 않습니다."),
                    ))
                }
            }
            p.summary = format!("관련 버전 후보 {n}묶음");
            p.note="이름 끝의 최종, 수정, 사본, (1), v2.1 등을 뺀 이름 기준입니다. 두 행을 Ctrl로 골라 문서 비교를 누르세요.".into();
        }
        _ => return Err("문서 동작 오류".into()),
    }
    if !report.issues.is_empty() {
        p.summary += &format!(" · 일부 결과 {}", report.summary())
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn text(lines: &[&str]) -> Document {
        let mut d = Document::default();
        for s in lines {
            d.push("글", s.to_string()).unwrap()
        }
        d
    }
    #[test]
    fn m02_empty_partial() {
        let mut doc = text(&["실습"]);
        doc.partial = true;
        for d in [doc, text(&[]), text(&[" "])] {
            assert_eq!(compare(&d, &d, true).0, "비교 불가")
        }
    }
    #[test]
    fn m02_changes() {
        let a = text(&["도커  네트워크", "IP 10.0.0.1", "80 MiB", "ls -a"]);
        let b = text(&["도커 네트워크", "IP 10.0.0.1", "80 MiB", "ls -a"]);
        assert_eq!(compare(&a, &b, false).0, "본문 차이");
        assert_eq!(compare(&a, &b, true).0, "본문만 일치");
        for v in ["81 MiB", "80 MB", "80 -MiB"] {
            let c = text(&["도커  네트워크", "IP 10.0.0.1", v, "ls -a"]);
            let (state, why) = compare(&a, &c, true);
            assert_eq!(state, "본문 차이");
            assert!(why.contains(v));
            if v.contains("81") {
                assert!(why.contains("숫자 변경"))
            }
        }
        assert!(diff(&text(&["가", "나"]), &text(&["가", "추가", "나"]), false).contains("+ B"));
        assert!(diff(&text(&["삭제", "나"]), &text(&["나"]), false).contains("− A"));
        assert_eq!(
            compare(&text(&["12", "3"]), &text(&["1", "23"]), true).0,
            "본문 차이"
        );
    }
    #[test]
    fn m02_context() {
        let d = text(&[
            "시작. 이전입니다.",
            "도커 네트워크 문장.",
            "이후입니다. 끝.",
        ]);
        assert_eq!(
            snippet(&d, "도커 네트워크").unwrap(),
            "이전입니다. 도커 네트워크 문장. 이후입니다."
        );
        assert!(snippet(&d, "없는 조건").is_none());
        assert!(snippet(&text(&["IP 10.0.0.1 설정."]), "10.0.0.1").is_some());
    }
    #[test]
    fn m02_versions() {
        for suffix in [" 최종", " 수정", " 사본", "(1)", "_v2.1", "_2026-12-31"] {
            let r = Entry::new(
                format!("교재{suffix}.hwpx").into(),
                Default::default(),
                Default::default(),
            );
            assert_eq!(base(&r), "교재");
        }
    }
}

#[cfg(test)]
#[test]
fn f19_values() {
    for (left, right) in [
        ("10.24.0.8/24", "10.24.0.9/24"),
        ("8080:80", "8081:80"),
        ("-p", "-P"),
        ("/srv/www", "/srv/www/"),
        ("1 GiB", "1 GB"),
        ("\"abc\"", "'abc'"),
    ] {
        let make = |s: &str| {
            let mut d = Document::default();
            d.push("tc", format!("{}  {s}", "교재".repeat(120)))
                .unwrap();
            d
        };
        for relax in [false, true] {
            let (title, detail) = compare(&make(left), &make(right), relax);
            assert_eq!(title, "본문 차이");
            assert!(
                detail.contains("값이 바뀜") && detail.contains(left) && detail.contains(right)
            );
        }
    }
}
