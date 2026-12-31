//! 물리 파일 기준 집계와 상대 경로 비교.

use crate::{model::*, scan::*};
use std::{
    collections::{BTreeMap, HashMap},
    io::{self, Read},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

pub fn volume(p: &Path) -> Option<(u64, u64)> {
    let (mut available, mut total) = (0, 0);
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide(p).as_ptr(), &mut available, &mut total, null_mut()) };
    (ok != 0).then_some((available, total))
}

#[derive(Default)]
pub struct Space {
    pub logical: u64,
    pub allocated: u64,
    pub shared: u64,
    pub attrs: [usize; 3],
    pub folders: BTreeMap<PathBuf, u64>,
    pub types: BTreeMap<String, u64>,
    pub large: Vec<usize>,
}

pub fn measure(rows: &Rows, found: &[usize]) -> Space {
    let mut out = Space::default();
    let mut ids = HashMap::new();
    for &i in found {
        let r = &rows[i];
        let m = r.meta;
        if ids.insert(m.id, i).is_some() {
            continue;
        }
        out.logical += m.size;
        out.allocated += m.alloc;
        for (n, flag) in [0x200, 0x800, 0x4000].into_iter().enumerate() {
            out.attrs[n] += usize::from(m.attrs & flag != 0)
        }
        if m.links > 1 {
            out.shared += m.alloc;
            continue;
        }
        *out.folders
            .entry(r.path.parent().unwrap().into())
            .or_default() += m.alloc;
        *out.types.entry(r.ext.clone()).or_default() += m.alloc;
        out.large.push(i)
    }
    out.large
        .sort_unstable_by_key(|&i| std::cmp::Reverse(rows[i].meta.size));
    out
}

pub fn capacity(p: &mut Page, v: &View, found: &[usize]) {
    let s = measure(&p.rows, found);
    p.items.clear();
    p.summary = format!(
        "논리 {} B · 할당 {} B · 공용 {} B 포함",
        s.logical, s.allocated, s.shared
    );
    p.note = format!(
        "처음 검사한 기준값\r\n{}\r\n\r\n희소 {} · 압축 {} · 암호화 {}\r\n폴더는 직속 파일 기준입니다. 각 표의 공용 점유는 한 번만 더합니다.\r\n",
        p.summary, s.attrs[0], s.attrs[1], s.attrs[2]
    );
    for (path, r) in &v.roots {
        if *r != Role::Skip
            && check_dirs(path).is_ok()
            && let Some((a, b)) = volume(path)
        {
            p.note += &format!(
                "\r\n{} · 여유 {} / 총 {}\r\n",
                show(path).chars().take(2).collect::<String>(),
                unit(a),
                unit(b)
            );
        }
    }
    let mut dirs: Vec<_> = s.folders.into_iter().collect();
    let mut types: Vec<_> = s.types.into_iter().collect();
    dirs.sort_by_key(|x| std::cmp::Reverse(x.1));
    types.sort_by_key(|x| std::cmp::Reverse(x.1));
    if s.shared > 0 {
        p.items.push(Line {
            title: "공용 점유 · 하드링크".into(),
            size: s.shared,
            kind: "공용".into(),
            detail: "여러 경로에 걸친 한 파일을 한 번 계산했습니다.".into(),
            ..Default::default()
        })
    }
    for (path, n) in dirs {
        let bar = "■".repeat(((n as u128 * 7).div_ceil(s.allocated.max(1) as u128)) as usize);
        p.items.push(Line {
            title: format!(
                "{bar} {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ),
            size: n,
            kind: "폴더 할당".into(),
            detail: show(&path),
            ..Default::default()
        })
    }
    for (ext, n) in types {
        p.items.push(Line {
            title: if ext.is_empty() {
                "확장자 없음".into()
            } else {
                ext
            },
            size: n,
            kind: "형식 할당".into(),
            ..Default::default()
        })
    }
    for i in s.large {
        p.items.push(Line {
            index: Some(i),
            size: p.rows[i].meta.size,
            kind: "파일 크기".into(),
            ..Default::default()
        })
    }
}

pub fn equal(a: &Entry, b: &Entry, c: &Control) -> io::Result<bool> {
    if a.meta.size != b.meta.size {
        return Ok(false);
    }
    let (mut x, mut y) = (a.reader()?, b.reader()?);
    let ok = compare(&mut x, &mut y, a.meta.size, c)?;
    if meta(&x)? != a.meta || meta(&y)? != b.meta {
        return Err(io::Error::other("검사 중 변경"));
    }
    Ok(ok)
}

pub fn compare(
    x: &mut impl Read,
    y: &mut impl Read,
    mut size: u64,
    c: &Control,
) -> io::Result<bool> {
    let (mut a, mut b) = (vec![0; 65536], vec![0; 65536]);
    while size != 0 {
        let n = size.min(a.len() as _) as usize;
        if !c.tick(n * 2) {
            return Err(io::Error::other("취소"));
        }
        x.read_exact(&mut a[..n])?;
        y.read_exact(&mut b[..n])?;
        if a[..n] != b[..n] {
            return Ok(false);
        }
        size -= n as u64;
    }
    Ok(x.read(&mut a[..1])? == 0 && y.read(&mut b[..1])? == 0)
}

pub fn pair(
    p: &mut Page,
    v: &View,
    found: &[usize],
    c: &Control,
    partial: bool,
) -> Result<(), String> {
    let roots = resolved(&v.roots);
    let dirs: Vec<_> = roots
        .iter()
        .filter(|(_, r)| *r != Role::Skip)
        .map(|x| &x.0)
        .collect();
    if dirs.len() != 2 || dirs[0].starts_with(dirs[1]) || dirs[1].starts_with(dirs[0]) {
        return Err("서로 겹치지 않는 폴더 두 개를 추가하세요.".into());
    }
    let mut map = BTreeMap::<&Path, [Option<usize>; 2]>::new();
    let mut sizes = HashMap::<(usize, u64), Vec<usize>>::new();
    for &i in found {
        let r = &p.rows[i];
        for (side, d) in dirs.iter().enumerate() {
            if let Ok(k) = r.path.strip_prefix(d) {
                map.entry(k).or_default()[side] = Some(i);
                sizes.entry((side, r.meta.size)).or_default().push(i);
            }
        }
    }
    p.items.clear();
    p.note = format!(
        "A  {}\r\nB  {}\r\n\r\n선택 조건의 파일만 대조합니다. 빈 폴더와 전체 트리의 일치는 보증하지 않습니다.",
        show(dirs[0]),
        show(dirs[1])
    );
    let mut counts = BTreeMap::new();
    for (k, pair) in map {
        if !c.tick(0) {
            return Err("취소".into());
        }
        let mut other = None;
        let (i, kind) = match pair {
            [Some(a), Some(b)] => {
                other = Some(b);
                (
                    a,
                    match equal(&p.rows[a], &p.rows[b], c) {
                        Ok(true) => "경로·내용 같음",
                        Ok(false) => "같은 경로 · 다름",
                        Err(_) => "미확인",
                    },
                )
            }
            [Some(i), None] | [None, Some(i)] => {
                let side = usize::from(pair[0].is_none());
                let r = &p.rows[i];
                let mut failed = partial;
                for &j in sizes.get(&(1 - side, r.meta.size)).into_iter().flatten() {
                    if !c.tick(0) {
                        return Err("취소".into());
                    }
                    match equal(r, &p.rows[j], c) {
                        Ok(true) => {
                            other = Some(j);
                            break;
                        }
                        Err(_) => failed = true,
                        _ => (),
                    }
                }
                (
                    i,
                    if other.is_some() {
                        "다른 경로 · 같음"
                    } else if failed {
                        "미확인"
                    } else if side == 0 {
                        "A에만 있음"
                    } else {
                        "B에만 있음"
                    },
                )
            }
            _ => continue,
        };
        *counts.entry(kind).or_insert(0) += 1;
        let detail = other
            .map(|j| format!("비교 경로\r\n{}", show(&p.rows[j].path)))
            .unwrap_or_default();
        p.items.push(Line {
            index: Some(i),
            size: p.rows[i].meta.size,
            title: k.to_string_lossy().into_owned(),
            kind: kind.into(),
            detail,
            ..Default::default()
        });
    }
    p.summary = counts
        .iter()
        .map(|(k, n)| format!("{k} {n}"))
        .collect::<Vec<_>>()
        .join(" · ");
    Ok(())
}
