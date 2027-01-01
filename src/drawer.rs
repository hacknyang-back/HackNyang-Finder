//! 서랍은 담은 때의 경로와 식별자를 기억한다. 판본은 편집 취소 대상에서 분리한다.
use crate::{
    collections::{Book, Key, Scope},
    digest::{Digest, hash},
    model::{Line, Page, unit},
    scan::*,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek},
    path::{Path, PathBuf},
    sync::Arc,
};
pub mod export;
use export::*;
pub type Result<T> = std::result::Result<T, String>;
pub const AGAIN: &str = "다른 범위 또는 장치예요. 이전 위치를 연결하고 다시 검사하세요.";
pub const LIMIT: usize = 100_000;
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Desk {
    pub scope: Option<Scope>,
    pub work: Work,
    pub editions: Vec<Arc<Plan>>,
    pub pending: Option<Plan>,
    pub log: Vec<String>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Work {
    pub drawers: Vec<Draft>,
    pub active: usize,
    pub calendar: Vec<(Key, String, String)>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Draft {
    #[serde(default)]
    pub favorite: bool,
    pub name: String,
    pub uid: u128,
    pub items: Vec<Arc<Pick>>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Pick {
    pub key: Key,
    pub origin: String,
    pub teacher: bool,
    pub omit: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Part {
    pub pick: Arc<Pick>,
    pub rel: PathBuf,
    pub sha: Digest,
    pub links: Vec<PathBuf>,
    pub unknown: usize,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Plan {
    pub uid: u128,
    pub name: String,
    pub number: usize,
    pub student: bool,
    #[serde(default)]
    pub persist: bool,
    pub parts: Vec<Part>,
    pub excluded: Vec<Arc<Pick>>,
    pub parent: PathBuf,
    pub parent_id: Id,
    pub token: String,
    pub stage_id: Option<Id>,
    pub started: u64,
    pub verified: u64,
    pub finished: u64,
    pub copied: u64,
    pub reused: u64,
    pub checked: usize,
    pub read: u64,
}
pub fn nonce() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
impl Desk {
    pub fn check(&self, scope: &Scope) -> std::result::Result<(), &'static str> {
        if self.scope.as_ref().is_some_and(|s| s != scope)
            || self.work.drawers.len() > 128
            || self
                .work
                .drawers
                .iter()
                .map(|d| d.items.len())
                .sum::<usize>()
                > LIMIT
            || self.work.calendar.len() > LIMIT
            || self.work.active >= self.work.drawers.len().max(1)
            || (self.scope.is_none()
                && (!self.work.drawers.is_empty()
                    || !self.work.calendar.is_empty()
                    || !self.editions.is_empty()
                    || self.pending.is_some()))
        {
            Err("서랍의 검사 범위 또는 크기를 확인하세요. 서랍 128개, 항목 총 10만 개까지예요.")
        } else {
            Ok(())
        }
    }
    pub fn last(&self) -> Option<&Plan> {
        let uid = self.work.current().ok()?.uid;
        self.editions
            .iter()
            .rev()
            .find(|e| e.uid == uid)
            .map(Arc::as_ref)
    }
    pub fn edition(&self, input: &str) -> Result<&Arc<Plan>> {
        let uid = self.work.current()?.uid;
        let number = if input.is_empty() {
            None
        } else {
            Some(
                input
                    .trim_end_matches('판')
                    .parse::<usize>()
                    .map_err(|_| "이름 칸에 판 번호를 입력하거나 비워 두세요.")?,
            )
        };
        self.editions
            .iter()
            .rev()
            .find(|p| p.uid == uid && number.is_none_or(|n| p.number == n))
            .ok_or_else(|| "이 서랍에 해당 판이 없어요. 작업 이력에서 번호를 확인하세요.".into())
    }
    pub fn event(&mut self, text: String) {
        self.log.push(format!("{} · {text}", stamp(now())));
        if self.log.len() > 100 {
            self.log.remove(0);
        }
    }
}
pub fn stamp(t: u64) -> String {
    if t == 0 {
        return "미완료".into();
    }
    format!(
        "{}:{:02}",
        crate::model::date((t as i64 + 11644473600) * 10_000_000),
        t % 60
    )
}
impl Work {
    pub fn current(&self) -> Result<&Draft> {
        self.drawers
            .get(self.active)
            .ok_or_else(|| "먼저 담거나 새 서랍을 만드세요.".into())
    }
    pub fn edit(&mut self) -> Result<&mut Draft> {
        self.drawers
            .get_mut(self.active)
            .ok_or_else(|| "먼저 서랍을 만드세요.".into())
    }
    pub fn create(&mut self, name: String, items: Vec<Arc<Pick>>) -> Result<()> {
        self.active = self.drawers.len();
        self.drawers.push(Draft {
            uid: nonce(),
            items,
            ..Default::default()
        });
        self.rename(name)
    }
    pub fn rename(&mut self, name: String) -> Result<()> {
        if name.trim().is_empty()
            || name.chars().count() > 100
            || name.chars().any(char::is_control)
            || self
                .drawers
                .iter()
                .enumerate()
                .any(|(i, d)| i != self.active && d.name == name)
        {
            return Err("다른 서랍 이름을 100자 이내로 입력하세요.".into());
        }
        self.edit()?.name = name;
        Ok(())
    }
    pub fn reconnect(&mut self, uid: u128, old: &Key, to: &Pick) -> Result<()> {
        let d = self.edit()?;
        if d.uid != uid || d.items.iter().any(|p| p.key.path == to.key.path) {
            return Err("원래 서랍을 선택하고 아직 담지 않은 다른 파일을 고르세요.".into());
        }
        let slot = d
            .items
            .iter_mut()
            .find(|p| &p.key == old)
            .ok_or("선택을 다시 확인하세요.")?;
        let p = Arc::make_mut(slot);
        p.key = to.key.clone();
        p.origin = "직접 다시 연결".into();
        p.teacher |= to.teacher;
        Ok(())
    }
    pub fn add(&mut self, items: Vec<Arc<Pick>>) -> Result<usize> {
        if self.drawers.is_empty() {
            self.create("첫 서랍".into(), vec![])?
        }
        let d = self.edit()?;
        let n = d.items.len();
        let mut paths = d
            .items
            .iter()
            .map(|i| i.key.path.clone())
            .collect::<HashSet<_>>();
        d.items.extend(
            items
                .into_iter()
                .filter(|p| paths.insert(p.key.path.clone())),
        );
        Ok(d.items.len() - n)
    }
}
impl Plan {
    pub fn output(&self, complete: bool) -> PathBuf {
        self.parent.join(format!(
            "{}-{}판-{}",
            if complete {
                if self.student { "학생용" } else { "자료" }
            } else {
                "준비중"
            },
            self.number,
            self.token
        ))
    }
    pub fn size(&self) -> u64 {
        self.parts.iter().map(|p| p.pick.key.size).sum()
    }
    pub fn checklist(&self) -> String {
        let mut count = 0;
        let mut example = String::new();
        let mut long = 0;
        let base = wide(show(&self.output(true))).len();
        for p in &self.parts {
            if base + wide(&p.rel).len() > 260 {
                long += 1
            }
            let note = attention(p);
            if !note.is_empty() {
                count += 1;
                if count <= 3 {
                    example += &format!(
                        "\r\n{} · {note}",
                        show(&p.rel).chars().take(80).collect::<String>()
                    )
                }
            }
        }
        format!(
            "직접 검수 {count}개 · 긴 경로 {long}개(일부 앱 제한){example}\r\n실행·외부 연결·개인정보 제거 검증은 하지 않아요."
        )
    }
    pub fn summary(&self) -> String {
        format!(
            "{} · {}판 · {}개 {} · 제외 {}개 · 직접 참조 {}개 · 외부·해석 미확인 {}개",
            self.name,
            self.number,
            self.parts.len(),
            unit(self.size()),
            self.excluded.len(),
            self.parts.iter().map(|p| p.links.len()).sum::<usize>(),
            self.parts.iter().map(|p| p.unknown).sum::<usize>()
        )
    }
}
pub const WARNING: &str = "바이트 그대로 복사합니다. GPS·개인정보와 원문 속 절대 경로가 남을 수 있어요. HTML·MD 일부 직접 참조만 대조해요. 외부·동적 연결, 본문 안전성, 실제 열람은 직접 확인하세요.";
pub fn teacher(text: &str) -> bool {
    let s = text.to_lowercase();
    [
        "정답",
        "강사용",
        "교사용",
        "teacher",
        "answer",
        "instructor",
    ]
    .iter()
    .any(|t| s.contains(t))
}
pub fn pick(r: &Entry, origin: &str, book: &Book) -> Result<Arc<Pick>> {
    if r.role != Role::Target
        || r.meta.links != 1
        || r.sensitive()
        || excluded(&r.path)
        || r.path.to_str().is_none()
    {
        return Err(format!("보호·민감·연결 자료는 담을 수 없어요. {}", r.name));
    }
    let key = Key::from(r);
    let teacher = book
        .tags
        .get(&key)
        .is_some_and(|t| t.iter().any(|s| teacher(s)));
    Ok(Arc::new(Pick {
        key,
        origin: origin.into(),
        teacher,
        omit: false,
    }))
}
pub fn references(path: &Path, f: &mut std::fs::File, len: u64) -> Result<(Vec<PathBuf>, usize)> {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "html" | "htm" | "md") {
        return Ok(Default::default());
    }
    if len > 2 << 20 {
        return Err("교재 직접 참조 확인은 파일당 2MiB까지예요.".into());
    }
    f.rewind().map_err(err)?;
    let mut b = Vec::new();
    f.take((2 << 20) + 1).read_to_end(&mut b).map_err(err)?;
    if b.len() as u64 != len {
        return Err("교재 길이가 바뀌었어요.".into());
    }
    crate::docs::lesson::links(&ext, &b)
}
pub struct Review {
    pub plan: Arc<Plan>,
    pub page: Arc<Page>,
    pub blocked: usize,
    pub suggest: Vec<Arc<Pick>>,
}
fn evidence(d: &Digest) -> String {
    d.iter().take(8).map(|x| format!("{x:02x}")).collect()
}
pub fn change(old: Option<&Part>, part: &Part) -> String {
    match old {
        Some(a) if a.sha == part.sha => "동일함".into(),
        Some(a) => format!(
            "내용 변경 · SHA-256 앞부분 {} → {}",
            evidence(&a.sha),
            evidence(&part.sha)
        ),
        None => "새로 들어옴".into(),
    }
}
pub fn attention(p: &Part) -> String {
    let ext = p
        .rel
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let mut notes = vec![];
    if p.unknown > 0 {
        notes.push("외부·동적 등 미확인")
    }
    if matches!(
        ext.as_str(),
        "exe"
            | "scr"
            | "bat"
            | "cmd"
            | "com"
            | "ps1"
            | "js"
            | "vbs"
            | "lnk"
            | "url"
            | "msi"
            | "sh"
            | "py"
            | "hta"
            | "docm"
            | "xlsm"
    ) {
        notes.push("실행 가능 · 배포 전 검토")
    }
    if matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "heic" | "png" | "webp" | "tiff" | "mov" | "mp4"
    ) {
        notes.push("위치 등 메타데이터 확인")
    }
    if matches!(ext.as_str(), "zip" | "7z" | "rar" | "gz" | "tar") {
        notes.push("압축 내부 미확인")
    }
    if ext == "css" {
        notes.push("스타일시트 내부 참조 미확인")
    }
    let name = show(&p.rel).to_lowercase();
    if ["해설", "풀이", "solution", "정답"]
        .iter()
        .any(|s| name.contains(s))
    {
        notes.push("해설 가능성 · 포함 여부 확인")
    }
    notes.join(" · ")
}
pub fn prepare(
    desk: &Desk,
    view: &crate::model::View,
    rows: Arc<Rows>,
    parent: Option<PathBuf>,
    student: bool,
    rebuild: bool,
    c: &Control,
) -> Result<Review> {
    let scope = desk.scope.as_ref().ok_or(AGAIN)?;
    let roots = validated(scope)?;
    let d = desk.work.current()?;
    let prev = desk.last();
    let mut plan = Plan {
        uid: d.uid,
        name: d.name.clone(),
        number: prev.map_or(1, |e| e.number + 1),
        student,
        token: format!("{:x}", nonce()),
        ..Default::default()
    };
    let mut page = Page {
        rows: rows.clone(),
        ..Default::default()
    };
    let mut blocked = 0;
    if let Some(parent) = parent {
        plan.parent = local(&parent).map_err(err)?;
        plan.parent_id = destination(&plan.parent, &roots)?.0;
        if plan.output(true).try_exists().map_err(err)?
            || plan.output(false).try_exists().map_err(err)?
        {
            return Err("출력 이름 충돌 · 새 위치를 고르세요.".into());
        }
    }
    let map = rows
        .iter()
        .enumerate()
        .map(|(i, r)| (&r.path, i))
        .collect::<HashMap<_, _>>();
    let mut suggestions = vec![];
    let mut seen = HashSet::new();
    let old = prev
        .into_iter()
        .flat_map(|e| &e.parts)
        .map(|p| (&p.pick.key.path, p))
        .collect::<HashMap<_, _>>();
    let items = if rebuild {
        prev.ok_or("확정한 판본이 없어요.")?
            .parts
            .iter()
            .map(|p| p.pick.clone())
            .collect::<Vec<_>>()
    } else {
        d.items.clone()
    };
    let mut names = HashSet::new();
    let mut prefixes = HashMap::new();
    let mut total_links = 0;
    let mut skipped = HashSet::new();
    let mut paths = HashMap::new();
    let positions = items
        .iter()
        .enumerate()
        .map(|(n, p)| (&p.key.path, n))
        .collect::<HashMap<_, _>>();
    let teachers = desk
        .work
        .drawers
        .iter()
        .flat_map(|d| &d.items)
        .filter(|a| a.teacher)
        .map(|a| &a.key.path)
        .collect::<HashSet<_>>();
    for (n, i) in items.iter().enumerate() {
        if !c.tick(0) {
            return Err("준비 취소".into());
        }
        let path = &i.key.path;
        let index = map.get(path).copied();
        let mut line = Line {
            group: n + 1,
            index,
            title: relative(path, &roots)
                .map(|p| show(&p))
                .unwrap_or_else(|_| {
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }),
            size: i.key.size,
            detail: i.origin.clone(),
            ..Default::default()
        };
        if i.omit {
            skipped.insert(path);
            plan.excluded.push(i.clone());
            line.kind = "이번 판 제외".into();
            page.items.push(line);
            continue;
        }
        let inspect = || -> Result<Part> {
            let r = &rows[index.ok_or("원본 미확인 · 다시 검사하세요.")?];
            let current = pick(r, &i.origin, &view.book)?;
            let rel = relative(path, &roots)?;
            if student
                && (i.teacher || current.teacher || teacher(&show(&rel)) || teachers.contains(path))
            {
                return Err("강사용 표시 또는 이름 충돌 · 이번 판에서 제외하세요.".into());
            }
            let (_pins, mut f) = source(&current.key)?;
            let sha = hash(&mut f, c).map_err(err)?;
            let (links, unknown) = references(path, &mut f, r.meta.size)?;
            if meta(&f).map_err(err)? != r.meta {
                return Err("검사 중 원본 변경".into());
            }
            let mut p = (*i.as_ref()).clone();
            p.key = current.key.clone();
            Ok(Part {
                pick: Arc::new(p),
                rel,
                sha,
                links,
                unknown,
            })
        };
        match inspect() {
            Ok(part) => {
                total_links += part.links.len();
                if total_links > 100_000 {
                    return Err("연결 10만 개를 넘었어요. 서랍을 나누세요.".into());
                }
                line.title = show(&part.rel);
                line.kind = change(old.get(path).copied(), &part);
                if !names.insert(line.title.to_uppercase())
                    || part.rel.ancestors().any(|a| {
                        prefixes
                            .insert(show(a).to_uppercase(), a.to_owned())
                            .is_some_and(|prev| prev != a)
                    })
                {
                    line.kind = "대소문자 경로 충돌".into();
                    blocked += 1
                }
                if rebuild
                    && old
                        .get(path)
                        .is_none_or(|a| a.sha != part.sha || a.rel != part.rel)
                {
                    line.kind += " · 옛 내용 복원 불가";
                    blocked += 1
                } else if !rebuild && i.key != part.pick.key {
                    line.kind += " · 현재판 확인 필요";
                    blocked += 1
                }
                line.detail += &format!(
                    "\r\nSHA-256 앞부분 {} · 외부·미확인 {}개",
                    evidence(&part.sha),
                    part.unknown
                );
                let note = attention(&part);
                if !note.is_empty() {
                    line.detail += &format!("\r\n직접 검수 · {note}");
                    if student {
                        line.kind += " · 직접 검수";
                    }
                }
                line.size = part.pick.key.size;
                paths.insert(path, plan.parts.len());
                plan.parts.push(part)
            }
            Err(reason) => {
                blocked += 1;
                line.kind = reason
            }
        }
        page.items.push(line)
    }
    for (path, &idx) in &paths {
        let part = &plan.parts[idx];
        let line = &mut page.items[positions[path]];
        let before = old.get(path).map(|a| a.links.as_slice()).unwrap_or(&[]);
        for link in before.iter().filter(|l| !part.links.contains(l)) {
            line.detail += &format!("\r\n참조 제거 · {}", show(link))
        }
        for link in &part.links {
            let dest = path.parent().ok_or(AGAIN)?.join(link);
            let prior = blocked;
            let reason = if let Some(&j) = paths.get(&dest) {
                let to = &plan.parts[j];
                if part.rel.parent().ok_or(AGAIN)?.join(link) != to.rel {
                    blocked += 1;
                    "구조 충돌 · 공통 상위 폴더를 고르세요".into()
                } else if !before.contains(link) {
                    "새 참조".into()
                } else {
                    change(old.get(&dest).copied(), to)
                }
            } else {
                blocked += 1;
                if skipped.contains(&dest)
                    || positions.contains_key(&dest)
                    || student && teachers.contains(&dest)
                {
                    "제외와 충돌 · 교재 또는 제외를 조정하세요".into()
                } else if let Some(&j) = map.get(&dest)
                    && let Ok(p) = pick(&rows[j], "참조 제안", &view.book)
                    && !(student && (p.teacher || teacher(&show(link))))
                {
                    if seen.insert(dest) {
                        suggestions.push(p)
                    }
                    "누락 · 참조 제안 확인".into()
                } else {
                    "원본 미확인 또는 강사용·보호 · 교재 확인 필요".into()
                }
            };
            if blocked > prior && !line.kind.starts_with("연결 확인") {
                line.kind = format!("연결 확인 · {}", line.kind)
            }
            line.detail += &format!("\r\n{} · {reason}", show(link))
        }
    }
    let new = plan
        .parts
        .iter()
        .filter(|x| !old.contains_key(&x.pick.key.path))
        .map(|x| (x.sha, &x.rel))
        .collect::<HashMap<_, _>>();
    for p in prev.into_iter().flat_map(|e| &e.parts) {
        let key = &p.pick.key;
        if !positions.contains_key(&key.path) {
            let kind = if let Some(other) = new.get(&p.sha) {
                format!("이름·위치 변경 후보 → {}", show(other))
            } else if !map.contains_key(&key.path) {
                "원본 미확인".into()
            } else {
                "이번 판 제외".into()
            };
            page.items.push(Line {
                title: show(&p.rel),
                kind,
                detail: "지난 판에만 포함".into(),
                ..Default::default()
            })
        }
    }
    for p in &suggestions {
        page.items.push(Line {
            title: show(&relative(&p.key.path, &roots)?),
            size: p.key.size,
            index: map.get(&p.key.path).copied(),
            kind: "참조 제안".into(),
            detail: "직접 승인해야 서랍에 담겨요.".into(),
            ..Default::default()
        })
    }
    page.items.sort_by_key(|l| match l.kind.as_str() {
        "동일함" => 3,
        "이번 판 제외" | "새로 들어옴" => 2,
        "참조 제안" => 1,
        _ => 0,
    });
    if plan.parts.is_empty() {
        blocked += 1
    }
    let location = if plan.parent.as_os_str().is_empty() {
        "폴더 선택 후 준비하세요.".into()
    } else {
        if let Err(reason) = export::space(&plan.parent, plan.size()) {
            blocked += 1;
            page.items.insert(
                0,
                Line {
                    title: reason,
                    kind: "저장 공간".into(),
                    ..Default::default()
                },
            );
        }
        show(&plan.output(true))
    };
    page.summary = format!(
        "해결할 항목 {blocked} · 제안 {}개 · {}",
        suggestions.len(),
        plan.summary()
    );
    page.note = format!(
        "{location}\r\n{}\r\n{WARNING}\r\n강사용은 표시하고 제외하세요. 변경은 서랍에서 현재 파일로 확인하세요.",
        format_args!("{}\r\n{}", page.summary, plan.checklist())
    );
    Ok(Review {
        plan: Arc::new(plan),
        page: Arc::new(page),
        blocked,
        suggest: suggestions,
    })
}

#[cfg(test)]
mod tests;
