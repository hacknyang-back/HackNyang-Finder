//! 원본에 쓰지 않는 판단. 경로별 소속과 물리 객체 수를 분리한다.
use crate::{
    model::{Line, Page, View},
    query::{Query, fold},
    scan::*,
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    sync::Arc,
};

pub const LIMIT: usize = 4096;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct Key {
    pub path: PathBuf,
    pub id: Id,
    pub born: i64,
    pub changed: i64,
    pub modified: i64,
    pub size: u64,
    pub role: Role,
}
impl From<&Entry> for Key {
    fn from(r: &Entry) -> Self {
        let m = r.meta;
        Self {
            path: r.path.clone(),
            id: m.id,
            born: m.created,
            changed: m.changed,
            modified: m.modified,
            size: m.size,
            role: r.role,
        }
    }
}
#[derive(Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Debug)]
pub struct Scope {
    pub roots: Roots,
    pub ids: Vec<(PathBuf, Id)>,
}
impl Scope {
    pub fn new(roots: &Roots, report: &Report) -> Self {
        Self {
            roots: roots.clone(),
            ids: report.ids.clone(),
        }
    }
}
#[derive(Clone, Default)]
pub struct Album {
    pub name: String,
    pub rule: Option<String>,
    pub scope: Scope,
    pub picks: BTreeMap<Key, bool>,
    pub cover: Option<Key>,
}
impl Album {
    fn reason(&self, r: &Entry, k: &Key, q: &[Query], view: &View) -> Option<String> {
        if let Some(&yes) = self.picks.get(k) {
            return yes.then(|| {
                if self.cover.as_ref() == Some(k) {
                    "대표 · 직접 지정".into()
                } else {
                    "직접 포함".into()
                }
            });
        }
        let rule = self.rule.as_ref()?;
        let hits = q
            .iter()
            .zip(rule.split(" | "))
            .filter_map(|(query, s)| query.with_view(r, view).then_some(s))
            .collect::<Vec<_>>();
        (!hits.is_empty()).then(|| format!("조건 일치 · {}", hits.join(" / ")))
    }
}
pub fn parse(rule: Option<&str>) -> Result<Vec<Query>, String> {
    let Some(rule) = rule else { return Ok(vec![]) };
    if rule.len() > 1024
        || rule.split(" | ").count() > 12
        || rule.split(" | ").any(|s| s.trim().is_empty())
    {
        return Err(
            "조건을 입력하세요. 공백은 모두, | 양쪽에 공백을 두면 하나라도 일치해요.".into(),
        );
    }
    rule.split(" | ").map(Query::parse).collect()
}
#[derive(Clone, Default)]
pub struct Baseline {
    pub scope: Scope,
    pub time: u64,
    pub files: BTreeMap<PathBuf, Key>,
}
#[derive(Default, Clone)]
pub struct Book {
    pub tags: Arc<BTreeMap<Key, BTreeSet<String>>>,
    pub albums: Vec<Arc<Album>>,
    pub active: usize,
    pub reviewed: Arc<BTreeSet<Key>>,
    pub baseline: Option<Arc<Baseline>>,
    pub dismissed: Arc<BTreeSet<(Key, Key)>>,
}
#[derive(Default)]
pub struct History {
    pub past: VecDeque<Book>,
    pub future: Vec<Book>,
}
impl History {
    pub fn apply(
        &mut self,
        b: &mut Book,
        action: impl FnOnce(&mut Book) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut next = b.clone();
        action(&mut next)?;
        if next.albums.len() > 128
            || next.albums.iter().map(|a| a.picks.len()).sum::<usize>()
                + next.tags.values().map(BTreeSet::len).sum::<usize>()
                + next.reviewed.len()
                + next.dismissed.len() * 2
                > LIMIT
        {
            return Err(
                "이번 창 한도 · 모음 128개, 직접 선택 4096개까지입니다. 기존 선택은 그대로예요."
                    .into(),
            );
        }
        self.past.push_back(std::mem::replace(b, next));
        if self.past.len() > 20 {
            self.past.pop_front();
        }
        self.future.clear();
        Ok(())
    }
    pub fn step(&mut self, b: &mut Book, redo: bool) -> bool {
        if redo {
            if let Some(next) = self.future.pop() {
                self.past.push_back(std::mem::replace(b, next));
                return true;
            }
        } else if let Some(old) = self.past.pop_back() {
            self.future.push(std::mem::replace(b, old));
            return true;
        }
        false
    }
}
impl Book {
    pub fn tag(&mut self, keys: Vec<Key>, name: &str, add: bool) -> Result<(), String> {
        let t = fold(name.trim());
        if t.is_empty()
            || t.chars().count() > 32
            || t.chars()
                .any(|c| c.is_whitespace() || matches!(c, '"' | '|' | ':') || c.is_control())
        {
            return Err("모음 이름 칸에 공백 없는 태그를 32자까지 입력하세요.".into());
        }
        if keys.is_empty() || keys.len() > LIMIT {
            return Err("파일 1~4096개를 선택하세요.".into());
        }
        let map = Arc::make_mut(&mut self.tags);
        for k in keys {
            if add {
                map.entry(k).or_default().insert(t.clone());
            } else if let Some(tags) = map.get_mut(&k) {
                tags.remove(&t);
                if tags.is_empty() {
                    map.remove(&k);
                }
            }
        }
        Ok(())
    }
    pub fn current(&self) -> Result<&Album, String> {
        self.albums
            .get(self.active)
            .map(Arc::as_ref)
            .ok_or("먼저 모음을 만드세요.".into())
    }
    pub fn edit(&mut self, scope: &Scope) -> Result<&mut Album, String> {
        if self.current()?.scope != *scope {
            return Err("모음을 만들 때의 폴더와 보호 조건을 다시 확인하세요.".into());
        }
        Ok(Arc::make_mut(&mut self.albums[self.active]))
    }
    pub fn named(
        &mut self,
        name: &str,
        rule: Option<String>,
        scope: &Scope,
        id: u16,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 48 || name.chars().any(char::is_control) {
            return Err("모음 이름을 1~48자로 입력하세요.".into());
        }
        if self.albums.iter().any(|a| fold(&a.name) == fold(name)) {
            return Err("같은 이름의 모음이 있어요.".into());
        }
        parse(rule.as_deref())?;
        if id == 73 {
            self.edit(scope)?.name = name.into();
            return Ok(());
        }
        let mut a = if id == 74 {
            self.edit(scope)?.clone()
        } else {
            Album {
                rule,
                scope: scope.clone(),
                ..Default::default()
            }
        };
        a.name = name.into();
        self.active = self.albums.len();
        self.albums.push(Arc::new(a));
        Ok(())
    }
    pub fn mark(&mut self, scope: &Scope, keys: Vec<Key>, id: u16) -> Result<(), String> {
        let keys = keys
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        if keys.is_empty() || keys.len() > LIMIT {
            return Err("목록에서 1~4096개를 선택하세요.".into());
        }
        if id == 80 || id == 81 {
            let set = Arc::make_mut(&mut self.reviewed);
            for k in keys {
                if id == 80 {
                    set.insert(k);
                } else {
                    set.remove(&k);
                }
            }
            return Ok(());
        }
        if id == 86 {
            let [a, b] = keys.as_slice() else {
                return Err("별개로 남길 두 파일을 선택하세요.".into());
            };
            Arc::make_mut(&mut self.dismissed).insert((a.min(b).clone(), a.max(b).clone()));
            return Ok(());
        }
        let a = self.edit(scope)?;
        if id == 72 && keys.len() != 1 {
            return Err("대표나 기준으로 쓸 하나만 고르세요.".into());
        }
        for k in keys {
            if id == 69 && a.cover.as_ref() == Some(&k) {
                continue;
            }
            if id == 72 {
                a.cover = Some(k.clone())
            } else if a.cover.as_ref() == Some(&k) {
                a.cover = None
            }
            if id == 71 || id == 70 && a.rule.is_none() {
                a.picks.remove(&k);
            } else {
                a.picks.insert(k, id != 70);
            }
        }
        Ok(())
    }
    pub fn checkpoint(&mut self, scope: Scope, rows: &Rows, report: &Report) -> Result<(), String> {
        if !complete(report) || scope.ids.is_empty() || rows.len() > 100_000 {
            return Err("일부 결과이거나 10만 개 한도를 넘었어요. 지난 기준은 유지합니다.".into());
        }
        self.baseline = Some(Arc::new(Baseline {
            scope,
            time: now(),
            files: rows
                .iter()
                .filter(|r| !r.sensitive())
                .map(|r| (r.path.clone(), Key::from(r.as_ref())))
                .collect(),
        }));
        self.reviewed = Arc::default();
        Ok(())
    }
}
pub fn complete(rep: &Report) -> bool {
    rep.issues
        .keys()
        .all(|s| matches!(s.as_str(), "기본·지정 제외" | "지정 제외"))
}
pub fn kind(r: &Entry) -> &'static str {
    match r.ext.as_str() {
        "jpg" | "jpeg" | "png" | "heic" | "heif" | "webp" | "avif" | "gif"
            if r.name.contains("캡처")
                || r.name.contains("screenshot")
                || r.name.contains("스크린샷") =>
        {
            "화면 캡처 후보"
        }
        "jpg" | "jpeg" | "png" | "heic" | "heif" | "webp" | "avif" | "gif" => "사진 후보",
        "pdf" | "hwp" | "hwpx" | "docx" | "md" | "txt" | "html" | "htm" => "교재 후보",
        "zip" | "7z" | "rar" | "msi" | "exe" | "tar" | "gz" => "설치·압축",
        "mp3" | "flac" | "wav" => "음악 후보",
        "mp4" | "mkv" | "mov" => "영상 후보",
        _ => "검토 필요",
    }
}
pub fn render(
    p: &mut Page,
    v: &View,
    report: &Report,
    found: &[usize],
    c: &Control,
) -> Result<(), String> {
    let b = &v.book;
    let scope = Scope::new(&v.roots, report);
    let album = if v.mode == 68 {
        Some(b.current()?)
    } else {
        None
    };
    if album.is_some_and(|a| a.scope != scope) {
        return Err("다른 범위이거나 연결이 바뀌었어요. 이전 분류를 적용하지 않았어요.".into());
    }
    let q = parse(album.and_then(|a| a.rule.as_deref()))?;
    let base = b.baseline.as_ref().filter(|s| s.scope == scope);
    if v.mode == 79 && (base.is_none() || !complete(report)) {
        return Err(
            "같은 폴더 전체 검사가 필요해요. 완료 후 ‘전체 확인’로 기준을 정하세요.".into(),
        );
    }
    let mut unique = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut blocked = 0;
    let mut days = BTreeMap::<String, usize>::new();
    let mut cover = false;
    let mut ids = BTreeSet::new();
    if let Some(old) = base.filter(|_| v.mode == 79) {
        ids.extend(old.files.values().map(|k| (k.id, k.born)))
    }
    for (pos, &i) in found.iter().enumerate() {
        if pos % 512 == 0 && !c.tick(0) {
            return Err("취소".into());
        }
        let r = &p.rows[i];
        if r.sensitive() {
            if v.mode == 79 {
                seen.insert(r.path.clone());
            }
            blocked += 1;
            continue;
        }
        let key = Key::from(r.as_ref());
        let reviewed = b.reviewed.contains(&key);
        let label = kind(r);
        let why = match v.mode {
            68 => {
                let a = album.unwrap();
                let Some(reason) = a.reason(r, &key, &q, v) else {
                    continue;
                };
                cover |= a.cover.as_ref() == Some(&key);
                reason
            }
            78 if reviewed => continue,
            79 => {
                seen.insert(r.path.clone());
                match base.unwrap().files.get(&r.path) {
                    Some(old) if old == &key => continue,
                    Some(old) if old.id != key.id || old.born != key.born => {
                        "같은 경로 · 교체 후보"
                    }
                    Some(old) if old.size != key.size => "내용 변경 확인 · 크기 다름",
                    Some(_) => "정보 변경 · 내용 재확인",
                    None if ids.contains(&(key.id, key.born)) => "이름·위치 변경 후보",
                    None => "처음 발견",
                }
                .into()
            }
            84 if !label.starts_with("사진") && !label.starts_with("화면") => continue,
            84 if !v.photos.is_empty() => match v.photos.get(&key) {
                Some(info) if info.conflict => "날짜 충돌".into(),
                Some(info) if info.taken.is_empty() => "촬영일 미상".into(),
                Some(info) => {
                    *days.entry(info.taken.clone()).or_default() += 1;
                    format!("{} · {}", info.taken, info.device)
                }
                None => "사진 분석 필요".into(),
            },
            85 if !label.starts_with("교재") => continue,
            _ => label.into(),
        };
        let tags = b
            .tags
            .get(&key)
            .map(|ts| format!(" · #{}", ts.iter().cloned().collect::<Vec<_>>().join(" #")))
            .unwrap_or_default();
        let why = why + &tags;
        unique.insert(r.meta.id);
        p.items.push(Line{index:Some(i),size:r.meta.size,kind:if reviewed{format!("검토 끝 · {why}")}else{why.clone()},
 detail:format!("왜 여기 있나요?\r\n{why}\r\n{label} · 이름과 확장자 기준\r\n모음에서 빼거나 조건대로 돌릴 수 있어요. 원본은 그대로예요."),..Default::default()})
    }
    if v.mode == 79 && v.text.is_empty() {
        for path in base
            .unwrap()
            .files
            .keys()
            .filter(|path| !seen.contains(*path))
        {
            p.items.push(Line {
                title: show(path),
                kind: "이번에 못 찾음".into(),
                detail: "삭제 여부는 알 수 없어요. 이전 목록만 표시합니다.".into(),
                ..Default::default()
            })
        }
    }
    let title = album.map_or("모아 보기", |a| a.name.as_str());
    p.summary = format!(
        "{title} · 결과 {}개 / {}개 · 고유 {}개 · 민감 제외 {blocked} · 원본 변경 0 · 사본 생성 0",
        p.items.len(),
        found.len(),
        unique.len()
    );
    p.note = format!(
        "같은 파일을 여러 모음에 넣어도 복사되지 않아요.\r\n\r\n{title}\r\n{}\r\n최근 20번 되돌리기 · 직접 선택 4096개까지",
        album
            .and_then(|a| a.rule.as_deref())
            .unwrap_or("직접 선택 · 파일 이름 기준")
    );
    if q.iter().any(Query::needs_text) {
        p.summary += &format!(" · 이번 본문 색인 {}개 기준", v.texts.len());
        p.note +=
            "\r\n제목은 첫 문단 후보입니다. 관련본 찾기로 이번 창에서 분석한 교재만 검사해요.";
    }
    if q.iter().any(Query::needs_photo) {
        p.summary += &format!(" · 사진 분석 {}개 기준", v.photos.len());
        p.note += "\r\n촬영일과 기기는 이번에 해독한 사진에서만 확인해요.";
    }
    if v.mode == 84 {
        p.note += "\r\n사진 분석 후 촬영일:2025-01, 촬영일:미상, 촬영일:충돌 또는 기기:Galaxy로 좁혀 보세요.";
        if !days.is_empty() {
            if v.col < 0 {
                p.items.sort_by(|a, b| a.kind.cmp(&b.kind));
            }
            p.note += &format!("\r\n촬영 {}일 · 최근 31일 표시", days.len());
            for (day, n) in days.iter().rev().take(31) {
                p.note += &format!("\r\n{day}  {n}장");
            }
        }
    }
    if let Some(old) = base {
        p.note += &format!(
            "\r\n지난 확인 {}",
            crate::model::date((old.time as i64 + 11644473600) * 10000000)
        );
    }
    if album.is_some_and(|a| a.cover.is_some()) && !cover {
        p.note += "\r\n대표가 보이지 않아요. 검색 조건, 연결 또는 그날과 달라진 파일을 확인하세요. 과거 원본은 저장하지 않았어요."
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry() -> Entry {
        Entry::new(
            r"C:\수업\도커.pdf".into(),
            Meta {
                links: 1,
                ..Default::default()
            },
            Role::Protect,
        )
    }
    #[test]
    fn f09_document_filters() {
        let mut view = View::default();
        let mut r = entry();
        let check = |v: &View, s: &str, r: &Entry| Query::parse(s).unwrap().with_view(r, v);
        assert!(!check(&view, "-본문:검토", &r));
        Arc::make_mut(&mut view.texts)
            .insert(Key::from(&r), "도커 입문\ndocker run -p 8080:80".into());
        assert!(check(&view, "제목:도커 본문:Docker 본문:8080", &r));
        assert!(!check(&view, "제목:8080", &r));
        r.meta.changed += 1;
        assert!(!check(&view, "본문:8080", &r));
    }
    #[test]
    fn f10_photo_filters() {
        let mut view = View::default();
        let mut r = entry();
        let matches = |v: &View, s: &str, r: &Entry| Query::parse(s).unwrap().with_view(r, v);
        assert!(!matches(&view, "-기기:phone", &r));
        assert!(Query::parse("촬영일:2023-02-29").is_err());
        Arc::make_mut(&mut view.photos).insert(
            Key::from(&r),
            crate::model::PhotoInfo {
                taken: "2024-02-29".into(),
                device: "My Phone".into(),
                conflict: false,
            },
        );
        assert!(matches(&view, "분석:사진 기기:phone 촬영일:2024-02", &r));
        Arc::make_mut(&mut view.photos)
            .get_mut(&Key::from(&r))
            .unwrap()
            .conflict = true;
        assert!(matches(&view, "촬영일:충돌", &r));
        assert!(!matches(&view, "촬영일:2024", &r));
        r.meta.changed += 1;
        assert!(!matches(&view, "분석:사진", &r));
    }
    #[test]
    fn f09_f26_filters() {
        let mut b = Book::default();
        let mut r = entry();
        let k = Key::from(&r);
        for t in ["소장", "Docker"] {
            b.tag(vec![k.clone()], t, true).unwrap();
        }
        let q = Query::parse("ㄷㅋ ext:pdf 태그:소장 tag:docker -분류:검토끝 분류:교재").unwrap();
        assert!(q.with_view(
            &r,
            &View {
                book: b.clone(),
                ..Default::default()
            }
        ));
        b.mark(&Scope::default(), vec![k.clone()], 80).unwrap();
        assert!(!q.with_view(
            &r,
            &View {
                book: b.clone(),
                ..Default::default()
            }
        ));
        b.tag(vec![k], "소장", false).unwrap();
        assert!(Query::parse("-태그:소장 태그:docker").unwrap().with_view(
            &r,
            &View {
                book: b.clone(),
                ..Default::default()
            }
        ));
        r.meta.changed += 1;
        assert!(Query::parse("분류:미분류 분류:미검토").unwrap().with_view(
            &r,
            &View {
                book: b.clone(),
                ..Default::default()
            }
        ));
    }
    #[test]
    fn f01_f02_membership() {
        let mut b = Book::default();
        let mut h = History::default();
        let s = Scope::default();
        let r = entry();
        let k = Key::from(&r);
        b.named("월요일", None, &s, 66).unwrap();
        b.mark(&s, vec![k.clone(), k.clone()], 72).unwrap();
        b.named("교재", Some("ext:pdf ㄷㅋ | docker".into()), &s, 67)
            .unwrap();
        let q = parse(b.current().unwrap().rule.as_deref()).unwrap();
        let visible = |b: &Book| {
            b.current()
                .unwrap()
                .reason(
                    &r,
                    &k,
                    &q,
                    &View {
                        book: b.clone(),
                        ..Default::default()
                    },
                )
                .is_some()
        };
        assert!(visible(&b));
        h.apply(&mut b, |b| b.mark(&s, vec![k.clone()], 70))
            .unwrap();
        assert!(!visible(&b));
        assert!(h.step(&mut b, false) && visible(&b));
        assert!(h.step(&mut b, true) && !visible(&b));
        b.mark(&s, vec![k.clone()], 71).unwrap();
        assert!(visible(&b));
        b.albums.pop();
        b.active = 0;
        assert_eq!(b.current().unwrap().cover, Some(k));
        assert_eq!(b.current().unwrap().picks.len(), 1);
        for _ in 0..21 {
            h.apply(&mut b, |_| Ok(())).unwrap()
        }
        assert_eq!(h.past.len(), 20);
    }
    #[test]
    fn f06_f07_no_inheritance() {
        let mut b = Book::default();
        let mut r = entry();
        let mut s = Scope::default();
        b.named("대표", None, &s, 66).unwrap();
        b.mark(&s, vec![Key::from(&r)], 72).unwrap();
        r.meta.created += 1;
        assert!(
            b.current()
                .unwrap()
                .reason(&r, &Key::from(&r), &[], &View::default())
                .is_none()
        );
        s.ids.push(("C:\\".into(), (123, [1; 16])));
        assert!(b.edit(&s).is_err());
        let mut report = Report::default();
        b.checkpoint(s.clone(), &vec![Arc::new(r)], &report)
            .unwrap();
        report.issue("접근 거부");
        assert!(b.checkpoint(s, &vec![], &report).is_err());
        assert_eq!(b.baseline.unwrap().files.len(), 1);
    }
}
