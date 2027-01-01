//! 명시적으로 요청한 파일명 동의어·헤더 확인. 확장자와 자료 형식은 다른 근거다.
use crate::{
    model::{Line, Page},
    query::fold,
    scan::*,
};
use std::io::Read;
#[derive(Clone)]
pub struct Dictionary(pub Vec<Vec<String>>);
impl Default for Dictionary {
    fn default() -> Self {
        Self(vec![
            vec!["linux".into(), "리눅스".into()],
            vec!["docker".into(), "도커".into()],
            vec!["kubernetes".into(), "k8s".into(), "쿠버네티스".into()],
        ])
    }
}
impl Dictionary {
    pub fn replace(&mut self, input: &str) -> Result<(), String> {
        let names = fold(input)
            .split('=')
            .map(|s| s.trim().to_string())
            .collect::<Vec<_>>();
        if names.len() > 10
            || names.iter().any(|n| n.is_empty() || n.len() > 96)
            || self.0.len() >= 64
        {
            return Err(
                "모음 이름 칸에 리눅스=Linux처럼 적으세요. 낱말 하나면 해당 묶음을 해제해요."
                    .into(),
            );
        }
        self.0.retain(|set| !set.iter().any(|s| names.contains(s)));
        if names.len() > 1 {
            self.0.push(names)
        }
        Ok(())
    }
    pub fn search(&self, p: &mut Page, query: &str, c: &Control) -> Result<(), String> {
        let key = fold(query.trim());
        if key.is_empty() {
            return Err("검색칸에 낱말을 입력하세요. 예) 도커".into());
        }
        let entries =
            self.0.iter().find(|names| names.contains(&key)).ok_or(
                "등록한 동의어가 없어요. 모음 이름 칸에 한글=English 형식으로 등록하세요.",
            )?;
        for (i, r) in p.rows.iter().enumerate() {
            if i % 1024 == 0 && !c.tick(0) {
                return Err("취소".into());
            }
            if r.sensitive() {
                continue;
            }
            if let Some(hit) = entries.iter().find(|s| r.name.contains(*s)) {
                let label = if r.name.contains(&key) {
                    "원문 일치"
                } else {
                    "동의어"
                };
                p.items.push(Line {
                    index: Some(i),
                    size: r.meta.size,
                    kind: label.into(),
                    detail: format!("파일명에서 일치 · {hit}\r\n{}", entries.join(" = ")),
                    ..Default::default()
                });
            }
        }
        p.items.sort_by_key(|s| s.kind == "동의어");
        p.summary = format!("선택한 폴더 전체 · 이름과 동의어 결과 {}개", p.items.len());
        p.note = entries.join(" = ");
        Ok(())
    }
}
fn signature(data: &[u8]) -> Option<&'static str> {
    [
        (b"\xff\xd8\xff".as_slice(), "jpg"),
        (b"\x89PNG\r\n\x1a\n", "png"),
        (b"%PDF-", "pdf"),
        (b"MZ", "exe"),
        (b"PK\x03\x04", "zip"),
        (b"7z\xbc\xaf\x27\x1c", "7z"),
    ]
    .into_iter()
    .find_map(|(sig, ext)| data.starts_with(sig).then_some(ext))
}
pub fn inspect(page: &mut Page, ids: &[usize], c: &Control) -> Result<(), String> {
    let (mut failed, mut conflicts) = (0, 0);
    for &i in ids {
        if !c.tick(0) {
            return Err("취소".into());
        }
        let r = &page.rows[i];
        let mut head = [0u8; 16];
        let known = if r.sensitive() || r.meta.links != 1 {
            None
        } else {
            r.reader().ok().and_then(|mut f| {
                let len = f.read(&mut head).ok()?;
                if !c.tick(len) || meta(&f).ok() != Some(r.meta) {
                    return None;
                }
                signature(&head[..len])
            })
        };
        let compatible = matches!(
            (known, r.ext.as_str()),
            (Some("jpg"), "jpeg")
                | (Some("zip"), "hwpx" | "docx" | "pptx" | "xlsx" | "jar")
                | (Some("exe"), "dll")
        );
        let (label, why) = match known {
            Some(ext) if compatible || r.ext == ext => ("머리글 일치", format!("{ext} 형식 후보")),
            Some(ext) => {
                conflicts += 1;
                (
                    "확장자 충돌",
                    format!("파일명 {} · 머리글 {ext} 후보", r.ext),
                )
            }
            None => {
                failed += 1;
                (
                    "다시 확인",
                    "지원 밖 형식, 링크, 민감한 경로 또는 읽기 실패".into(),
                )
            }
        };
        page.items.push(Line{index:Some(i),kind:label.into(),size:r.meta.size,detail:format!("{why}\r\n앞쪽 16바이트 이내만 확인했어요. 실행·압축 해제와 안전 여부 검사는 하지 않습니다."),..Default::default()});
    }
    page.items.sort_by_key(|l| l.kind != "확장자 충돌");
    page.summary = format!(
        "다운로드 검토 {}개 · 확장자 충돌 {conflicts} · 미확인 {failed} · 실행 0",
        ids.len()
    );
    Ok(())
}
#[test]
fn f26() {
    assert_eq!(signature(b"MZnot-an-image"), Some("exe"));
    assert_eq!(signature(b"PK"), None);
    let mut d = Dictionary::default();
    d.replace("도커=컨테이너").unwrap();
    assert!(d.0.iter().all(|s| !s.contains(&"docker".into())));
}
