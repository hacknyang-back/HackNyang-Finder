//! 빈 양식과 반복 머리말의 영향을 줄이기 위해 서로 다른 공통 문단을 센다.
use super::*;
use crate::{
    collections::Key,
    model::{Line, Page, View},
    query::fold,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    hash::{DefaultHasher, Hash, Hasher},
};
fn features(d: &Document) -> BTreeSet<u64> {
    d.blocks
        .iter()
        .filter_map(|(kind, s)| {
            let mut h = DefaultHasher::new();
            let norm = fold(&s.split_whitespace().collect::<Vec<_>>().join(" "));
            if norm.chars().count() < 6 {
                return None;
            }
            kind.hash(&mut h);
            norm.hash(&mut h);
            Some(h.finish())
        })
        .take(256)
        .collect()
}
pub fn find(p: &mut Page, ids: &[usize], v: &View, c: &Control) -> std::result::Result<(), String> {
    let mut bins = BTreeMap::<u64, Vec<usize>>::new();
    let mut docs = BTreeMap::new();
    let mut missed = 0;
    let mut room = 16 * 1024 * 1024;
    let mut requested = 0;
    for &i in ids {
        let r = &p.rows[i];
        if !view::supported(r) {
            continue;
        }
        if !c.tick(0) {
            return Err("취소".into());
        }
        requested += 1;
        if requested > 10000 {
            missed += 1;
            continue;
        }
        let sig = match worker::read(r, c) {
            Ok(d) if !d.partial => {
                if d.has_text() && d.size <= room.min(256 * 1024) {
                    let text = fold(
                        &d.blocks
                            .iter()
                            .map(|(_, s)| s.trim())
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                    if text.len() <= room && text.len() <= 256 * 1024 {
                        room -= text.len();
                        std::sync::Arc::make_mut(&mut p.texts).insert(Key::from(r.as_ref()), text);
                    }
                }
                features(&d)
            }
            _ => BTreeSet::new(),
        };
        if sig.len() < 2 {
            missed += 1;
            p.items.push(Line {
                index: Some(i),
                size: r.meta.size,
                kind: "판단 보류".into(),
                detail: "읽지 못했거나 비교할 서로 다른 문단이 두 개 미만이에요.".into(),
                ..Default::default()
            });
            continue;
        }
        for &block in &sig {
            let bucket = bins.entry(block).or_default();
            if bucket.len() <= 64 {
                bucket.push(i)
            }
        }
        docs.insert(i, sig);
    }
    let mut results = vec![];
    let mut skipped = 0;
    for (&a, sig) in &docs {
        if !c.tick(0) {
            return Err("취소".into());
        }
        let mut others = BTreeSet::new();
        for h in sig {
            let bin = &bins[h];
            if bin.len() > 64 {
                skipped += 1;
                continue;
            }
            others.extend(bin.iter().copied().filter(|&i| i > a))
        }
        for b in others.into_iter().take(256) {
            let common = sig.intersection(&docs[&b]).count();
            let total = sig.len().max(docs[&b].len());
            if common >= 2 && common * 3 >= total * 2 {
                let x = Key::from(p.rows[a].as_ref());
                let y = Key::from(p.rows[b].as_ref());
                if !v
                    .book
                    .dismissed
                    .contains(&(if x < y { (x, y) } else { (y, x) }))
                {
                    if results.len() >= 20000 {
                        skipped += 1;
                        break;
                    }
                    results.push((
                        std::cmp::Reverse(common * 1000 / total),
                        a,
                        b,
                        common,
                        total,
                    ));
                }
            }
        }
    }
    results.sort_unstable();
    let mut items = vec![];
    for (n, &(_, a, b, common, total)) in results.iter().enumerate() {
        for i in [a, b] {
            items.push(Line{index:Some(i),size:p.rows[i].meta.size,kind:format!("교재 후보 {}",n+1),detail:format!("표본 문단 특징 {common}/{total} 일치 · 순서와 그림 미검사\r\n두 행을 선택해 문서 비교로 원문을 확인하세요. 편집 순서와 최신본은 알 수 없어요."),..Default::default()})
        }
    }
    items.append(&mut p.items);
    p.items = items;
    p.summary = format!(
        "교재 {}개 분석 · 관련 후보 {}쌍 · 보류 {missed} · 과밀 제외 {skipped}",
        docs.len(),
        results.len()
    );
    p.note = format!(
        "{}\r\n파일당 앞쪽 256개 문단 특징, 각 자료당 후보 256개까지 확인합니다. 본문은 디스크에 저장하지 않아요.",
        p.summary
    );
    p.summary += &format!(" · 본문 색인 {}/{requested}", p.texts.len());
    p.note += &format!(
        "\r\n이 창의 본문 색인 {}/{requested}개 · 파일당 256KiB, 전체 16MiB까지. 제목은 첫 문단 후보입니다. 예) 제목:도커 본문:8080",
        p.texts.len()
    );
    Ok(())
}
