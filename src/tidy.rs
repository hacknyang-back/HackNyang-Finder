//! 무엇을 어디로 치울지 정한다. 여기서는 아무것도 옮기지 않는다.
//! 내용이 똑같은 파일만 치우자고 하고, 비슷한 것은 건드리지 않는다.
use crate::{
    digest::digest,
    find::TICKS,
    list::*,
    plan::{group, restricted},
    scan::{Control, Entry, Role, secret},
    vault::*,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

pub const BIG: u64 = 1 << 30;
pub const OLD: i64 = 90 * 86400 * TICKS;
pub const ROOMS: [&str; 4] = ["문서", "그림", "영상", "묶음과 설치 파일"];

/// 정리할 폴더 안의 파일 하나. 이름과 크기, 시각만 안다.
#[derive(Clone, Debug)]
pub struct Thing {
    pub path: PathBuf,
    pub ext: String,
    pub kind: Kind,
    pub size: u64,
    pub modified: i64,
    pub created: i64,
    pub cloud: bool,
    /// 정리할 폴더 바로 아래에 있는지.
    pub loose: bool,
    /// 프로그램이나 만드는 중인 자료와 함께 있는지.
    pub shut: bool,
}
#[derive(Default, Clone)]
pub struct Survey {
    pub dir: PathBuf,
    pub things: Vec<Thing>,
    /// 바로 아래의 폴더 이름. 웹 페이지와 짝인 폴더를 알아본다.
    folders: HashSet<String>,
    pub bytes: u64,
    /// 통째로 건너뛴 폴더의 수.
    pub shut: usize,
    pub denied: usize,
}
pub struct Draft {
    pub plan: Plan,
    pub left: BTreeMap<Why, usize>,
}
impl Draft {
    pub fn bytes(&self) -> u64 {
        self.plan.moves.iter().map(|m| m.mark.size).sum()
    }
}

/// 이 파일이 든 폴더는 프로그램이나 만드는 중인 자료로 본다. 파일 하나만 빠져도 망가질 수 있다.
fn living(ext: &str) -> bool {
    matches!(
        ext,
        "exe"
            | "dll"
            | "sys"
            | "ocx"
            | "so"
            | "jar"
            | "msi"
            | "html"
            | "htm"
            | "css"
            | "js"
            | "ts"
            | "jsx"
            | "tsx"
            | "vue"
            | "py"
            | "ipynb"
            | "rs"
            | "c"
            | "cpp"
            | "h"
            | "java"
            | "class"
            | "kt"
            | "cs"
            | "go"
            | "php"
            | "rb"
            | "sh"
            | "bat"
            | "cmd"
            | "ps1"
            | "sql"
            | "sln"
            | "csproj"
            | "gradle"
            | "toml"
            | "lock"
            | "yml"
            | "yaml"
            | "unity"
            | "blend"
            | "prproj"
            | "aep"
            | "vmx"
            | "vmdk"
            | "vhd"
            | "vhdx"
            | "vdi"
            | "db"
            | "sqlite"
            | "pst"
            | "ost"
    )
}

/// 정리해도 되는 폴더인지. 드라이브 전체, 내 폴더 전체, 프로그램과 개발 폴더는 받지 않는다.
pub fn allow(p: &Path) -> Result<PathBuf, &'static str> {
    let p = crate::engine::accept(p).map_err(|e| {
        if e.contains("프로그램") {
            "Windows나 프로그램이 쓰는 폴더는 정리하지 않아요."
        } else {
            e
        }
    })?;
    if p.parent().is_none() {
        return Err("드라이브 전체는 정리하지 않아요. 폴더 하나를 골라 주세요.");
    }
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    if home
        .as_ref()
        .is_some_and(|h| h.starts_with(&p) || p.starts_with(h.join("AppData")))
    {
        return Err("내 폴더 전체는 정리하지 않아요. 다운로드처럼 안의 폴더를 골라 주세요.");
    }
    let stage = crate::shell::STAGE.get().and_then(|s| s.parent());
    if p.ancestors()
        .take_while(|a| cfg!(not(test)) && Some(*a) != stage)
        .any(|a| a.join(".git").exists())
        || p.join(".git").exists()
    {
        return Err("개발 중인 폴더예요(.git). 정리하지 않아요.");
    }
    if p.iter().any(|c| c == VAULT) {
        return Err("파인더 보관함은 정리하지 않아요.");
    }
    Ok(p)
}
/// 같은 드라이브의 보관함 자리.
pub fn vault_of(dir: &Path) -> PathBuf {
    if let Some(s) = crate::shell::STAGE.get() {
        return plain(s).join(VAULT);
    }
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    match home.filter(|h| dir.starts_with(h)) {
        Some(h) => h.join(VAULT),
        None => dir.ancestors().last().unwrap_or(dir).join(VAULT),
    }
}
/// OneDrive 안이면 다른 기기에도 반영된다고 알려야 한다.
pub fn synced(dir: &Path) -> bool {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(std::env::var_os)
        .any(|o| !o.is_empty() && dir.starts_with(PathBuf::from(o)))
        || dir.iter().any(|c| {
            let s = c.to_string_lossy();
            s == "OneDrive" || s.starts_with("OneDrive - ")
        })
}

pub fn survey(dir: &Path, go: &dyn Fn() -> bool) -> std::io::Result<Survey> {
    let mut out = Survey {
        dir: dir.into(),
        ..Default::default()
    };
    let mut skipped = Skipped::default();
    let (top, below) = list(dir, &mut skipped)?;
    let add = |f: &Folder, loose: bool, shut: &mut bool, to: &mut Vec<Thing>| {
        for r in f.rows.iter().filter(|r| r.kind != Kind::Folder) {
            let ext = f.ext(r);
            *shut |= !loose && living(&ext);
            to.push(Thing {
                path: f.file(r),
                ext,
                kind: r.kind,
                size: r.size,
                modified: r.modified,
                created: r.created,
                cloud: r.flags & CLOUD != 0,
                loose,
                shut: false,
            })
        }
    };
    add(&top, true, &mut false, &mut out.things);
    for r in top.rows.iter().filter(|r| r.kind == Kind::Folder) {
        out.folders.insert(top.name(r).to_lowercase());
    }
    for d in below {
        let (mut shut, mut denied, mut things, mut stack) = (false, false, vec![], vec![d]);
        while let Some(d) = stack.pop() {
            if !go() {
                return Ok(out);
            }
            shut |= d.join(".git").exists();
            match list(&d, &mut skipped) {
                Ok((f, more)) => {
                    add(&f, false, &mut shut, &mut things);
                    stack.extend(more)
                }
                // 다 보지 못한 폴더는 안전한 쪽으로 건너뛴다.
                Err(_) => denied = true,
            }
        }
        out.denied += denied as usize;
        out.shut += (shut && !denied) as usize;
        things.iter_mut().for_each(|t| t.shut = shut || denied);
        out.things.extend(things)
    }
    out.bytes = out.things.iter().map(|t| t.size).sum();
    Ok(out)
}

/// 이름에 복사한 흔적이 있는지. `과제(3)`, `과제 - 복사본`, `report copy`.
pub fn copied(p: &Path) -> bool {
    let s = p
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .trim_end()
        .to_lowercase();
    if s.contains("복사본") || s.contains("사본") || s.ends_with(" copy") || s.contains(" - copy")
    {
        return true;
    }
    s.strip_suffix(')')
        .and_then(|s| s.rsplit_once('('))
        .is_some_and(|(head, n)| {
            !head.is_empty()
                && !n.is_empty()
                && n.len() <= 3
                && n.bytes().all(|c| c.is_ascii_digit())
        })
}
fn spelled(p: &Path) -> bool {
    p.to_str().is_some()
}
fn mine(p: &Path) -> bool {
    std::env::current_exe().is_ok_and(|e| plain(&e) == p)
}
fn note(left: &mut BTreeMap<Why, usize>, w: Why) {
    *left.entry(w).or_default() += 1
}
/// 계획에 넣을 수 있는지. 내용은 아직 읽지 않는다.
fn able(t: &Thing) -> Result<crate::scan::Meta, Why> {
    if t.cloud {
        return Err(Why::Cloud);
    }
    if !spelled(&t.path) {
        return Err(Why::Name);
    }
    if secret(&t.path) {
        return Err(Why::Secret);
    }
    fit(&look(&t.path)?)
}
fn room_name(at: i64, what: &str) -> String {
    format!("{} {what}", crate::home::stamp_words(at))
}
fn fresh_room(dir: &Path, at: i64, what: &str) -> PathBuf {
    let (top, name) = (vault_of(dir), room_name(at, what));
    (1..)
        .map(|n| {
            top.join(if n == 1 {
                name.clone()
            } else {
                format!("{name} ({n})")
            })
        })
        .find(|p| p.symlink_metadata().is_err())
        .unwrap()
}

/// 똑같은 파일. `list`는 정리할 폴더 밖에서 이미 기억하는 목록이다.
pub fn same(
    sv: &Survey,
    list: &List,
    at: i64,
    c: &Control,
    tell: &mut dyn FnMut(usize, usize),
) -> Option<Draft> {
    let mut left = BTreeMap::new();
    let mut by: HashMap<(&str, u64), Vec<&Thing>> = HashMap::new();
    for t in sv.things.iter().filter(|t| t.size > 0 && !t.shut) {
        by.entry((&t.ext, t.size)).or_default().push(t)
    }
    let mut out: HashMap<(String, u64), Vec<(PathBuf, i64)>> = HashMap::new();
    for f in list.0.iter().filter(|f| !f.path.starts_with(&sv.dir)) {
        for r in f
            .rows
            .iter()
            .filter(|r| r.size > 0 && r.kind != Kind::Folder && r.flags & CLOUD == 0)
        {
            let ext = f.ext(r);
            if by.contains_key(&(ext.as_str(), r.size)) {
                out.entry((ext, r.size)).or_default().push((f.file(r), 0))
            }
        }
    }
    by.retain(|k, v| v.len() > 1 || out.contains_key(&(k.0.to_string(), k.1)));
    let mut sets = by.into_iter().collect::<Vec<_>>();
    sets.sort_by(|a, b| b.0.1.cmp(&a.0.1).then(a.0.0.cmp(b.0.0)));
    let all = sets.iter().map(|s| s.1.len()).sum::<usize>();
    let (mut seen, mut moves) = (0, vec![]);
    let dest = fresh_room(&sv.dir, at, "똑같은 파일");
    for ((ext, size), things) in sets {
        let mut rows = vec![];
        for t in &things {
            if !c.tick(0) {
                return None;
            }
            match able(t) {
                Ok(m) => {
                    let e = Entry::new(t.path.clone(), m, Role::Target);
                    if restricted(&e) {
                        note(&mut left, Why::Live)
                    } else {
                        rows.push(Arc::new(e))
                    }
                }
                Err(w) => note(&mut left, w),
            }
        }
        if !rows.is_empty() {
            for (p, _) in out.remove(&(ext.to_string(), size)).unwrap_or_default() {
                // 밖의 파일은 남길 것으로만 쓴다. 옮기지 않는다.
                if spelled(&p)
                    && !secret(&p)
                    && let Ok(f) = look(&p)
                    && let Ok(m) = crate::scan::meta(&f)
                {
                    rows.push(Arc::new(Entry::new(p, m, Role::Protect)))
                }
            }
        }
        if rows.len() > 1 {
            let found = (0..rows.len()).collect::<Vec<_>>();
            let g = group(&rows, &found, c, digest).ok()?;
            for i in g.bad {
                if rows[i].role == Role::Target {
                    note(&mut left, Why::Changed)
                }
            }
            for set in g.same {
                sort_set(&rows, set, sv, &dest, &mut moves)
            }
        }
        seen += things.len();
        tell(seen, all)
    }
    // 가장 많이 자리를 차지하는 것부터 보인다.
    Some(Draft {
        plan: Plan {
            card: 0,
            dir: sv.dir.clone(),
            at,
            room: Some(dest),
            moves,
        },
        left,
    })
}
fn sort_set(rows: &[Arc<Entry>], set: Vec<usize>, sv: &Survey, dest: &Path, moves: &mut Vec<Move>) {
    let rank = |i: &usize| {
        let r = &rows[*i];
        (
            r.role == Role::Target,
            copied(&r.path),
            r.meta.created,
            r.path.as_os_str().len(),
            r.path.clone(),
        )
    };
    let mut set = set;
    set.sort_by_key(rank);
    let keep = &rows[set[0]];
    let (a, b) = (rank(&set[0]), rank(&set[1]));
    let why = if !a.0 {
        "정리할 폴더 밖에 있어서"
    } else if a.1 != b.1 {
        "이름에 복사한 표시가 없어서"
    } else if a.2 != b.2 {
        "먼저 생겨서"
    } else {
        "이름이 더 짧거나 앞이라서"
    };
    for &i in &set[1..] {
        let r = &rows[i];
        if r.role != Role::Target {
            continue;
        }
        let Ok(rest) = r.path.strip_prefix(&sv.dir) else {
            continue;
        };
        moves.push(Move {
            from: r.path.clone(),
            to: dest.join(rest),
            mark: Mark::of(&r.meta),
            print: [0; 32],
            keep: Some((keep.path.clone(), Mark::of(&keep.meta))),
            note: why.into(),
        })
    }
}

fn single(t: &Thing, to: PathBuf, note: String) -> Result<Move, Why> {
    able(t)?;
    let mut f = look(&t.path)?;
    let m = fit(&f)?;
    let print = print(&mut f, m.size).map_err(|_| Why::Open)?;
    Ok(Move {
        from: t.path.clone(),
        to,
        mark: Mark::of(&m),
        print,
        keep: None,
        note,
    })
}
/// 종류별 폴더의 차례. 소리와 모르는 파일은 그대로 둔다.
fn room_of(t: &Thing) -> Option<usize> {
    match t.kind {
        Kind::Document => Some(0),
        Kind::Picture => Some(1),
        Kind::Video => Some(2),
        Kind::Bundle => Some(3),
        _ if matches!(t.ext.as_str(), "exe" | "msi" | "msix" | "appx") => Some(3),
        _ => None,
    }
}
/// 바로 아래의 파일만 같은 폴더 안 네 곳으로 나눈다. 이름은 바꾸지 않는다.
pub fn kinds(sv: &Survey, at: i64, c: &Control) -> Option<Draft> {
    let mut left = BTreeMap::new();
    let mut moves = vec![];
    let films = sv
        .things
        .iter()
        .filter(|t| t.loose && t.kind == Kind::Video)
        .filter_map(|t| Some(t.path.file_stem()?.to_string_lossy().to_lowercase()))
        .collect::<HashSet<_>>();
    for t in sv.things.iter().filter(|t| t.loose && !mine(&t.path)) {
        if !c.tick(0) {
            return None;
        }
        let stem = t
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        // 자막은 이름이 같은 영상과 함께 간다.
        let film = matches!(t.ext.as_str(), "srt" | "smi" | "ass" | "vtt") && films.contains(&stem);
        let Some(n) = (if film { Some(2) } else { room_of(t) }) else {
            continue;
        };
        if matches!(t.ext.as_str(), "html" | "htm")
            && ["_files", ".files", "_파일"]
                .iter()
                .any(|s| sv.folders.contains(&format!("{stem}{s}")))
        {
            note(&mut left, Why::Page);
            continue;
        }
        let to = sv
            .dir
            .join(ROOMS[n])
            .join(t.path.file_name().unwrap_or_default());
        if to.symlink_metadata().is_ok() {
            note(&mut left, Why::Taken);
            continue;
        }
        match single(t, to, ROOMS[n].into()) {
            Ok(m) => moves.push((n, m)),
            Err(w) => note(&mut left, w),
        }
    }
    moves.sort_by_key(|m| m.0);
    Some(Draft {
        plan: Plan {
            card: 1,
            dir: sv.dir.clone(),
            at,
            room: None,
            moves: moves.into_iter().map(|m| m.1).collect(),
        },
        left,
    })
}
/// 90일 넘게 바뀌지 않은 설치 파일. 받은 날과 바뀐 날 가운데 늦은 쪽을 본다.
pub fn setups(sv: &Survey, at: i64, c: &Control) -> Option<Draft> {
    let mut left = BTreeMap::new();
    let mut moves = vec![];
    let dest = fresh_room(&sv.dir, at, "설치 파일");
    for t in sv.things.iter().filter(|t| {
        t.loose
            && matches!(t.ext.as_str(), "exe" | "msi" | "iso")
            && at - t.modified.max(t.created) > OLD
            && !mine(&t.path)
    }) {
        if !c.tick(0) {
            return None;
        }
        let days = (at - t.modified.max(t.created)) / (86400 * TICKS);
        let mut note_ = format!("{days}일 전 파일");
        if t.ext == "iso" {
            note_ += " · 가상 PC가 쓰고 있을 수 있어요"
        }
        match single(t, dest.join(t.path.file_name().unwrap_or_default()), note_) {
            Ok(m) => moves.push(m),
            Err(w) => note(&mut left, w),
        }
    }
    moves.sort_by_key(|m| std::cmp::Reverse(m.mark.size));
    Some(Draft {
        plan: Plan {
            card: 2,
            dir: sv.dir.clone(),
            at,
            room: Some(dest),
            moves,
        },
        left,
    })
}
/// 1 GB가 넘는 파일. 보여 주기만 한다.
pub fn big(sv: &Survey) -> Vec<Thing> {
    let mut v = sv
        .things
        .iter()
        .filter(|t| t.size > BIG)
        .cloned()
        .collect::<Vec<_>>();
    v.sort_by_key(|t| std::cmp::Reverse(t.size));
    v
}

#[cfg(test)]
#[path = "tidy_tests.rs"]
mod tests;
