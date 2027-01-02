//! 내용 검증과 읽기 전용 계획. 해시 충돌은 바이트 비교로 분리한다.

use crate::{digest::*, model::*, query::bytes, scan::*, space::*};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    os::windows::io::AsRawHandle,
    path::Path,
    ptr::null_mut,
};
use windows_sys::Win32::Storage::FileSystem::*;

pub fn ntfs(f: &File) -> bool {
    let mut fs = [0; 32];
    unsafe {
        GetVolumeInformationByHandleW(
            f.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            fs.as_mut_ptr(),
            32,
        ) != 0
            && fs[..5] == [78, 84, 70, 83, 0]
    }
}

pub fn streams_ok(f: &File) -> bool {
    let mut buf = [0u64; 512];
    let ok = unsafe {
        GetFileInformationByHandleEx(
            f.as_raw_handle(),
            FileStreamInfo,
            buf.as_mut_ptr().cast(),
            4096,
        )
    };
    if ok == 0 {
        return false;
    }
    let s = unsafe { &*(buf.as_ptr() as *const FILE_STREAM_INFO) };
    s.NextEntryOffset == 0
        && s.StreamNameLength == 14
        && unsafe { std::slice::from_raw_parts(s.StreamName.as_ptr(), 7) }
            == [58, 58, 36, 68, 65, 84, 65]
}

pub fn restricted(r: &Entry) -> bool {
    managed(&r.path)
        || matches!(
            r.ext.as_str(),
            "vmx"
                | "vmdk"
                | "vmem"
                | "vmsn"
                | "vmsd"
                | "vhd"
                | "vhdx"
                | "avhdx"
                | "vdi"
                | "db"
                | "sqlite"
                | "pst"
                | "ost"
                | "bak"
                | "mdf"
                | "ldf"
                | "eml"
        )
}

pub fn eligible(r: &Entry) -> Result<(), &'static str> {
    if restricted(r)
        || r.meta.links != 1
        || r.meta.size == 0
        || r.meta.attrs & !(FILE_ATTRIBUTE_NORMAL | FILE_ATTRIBUTE_ARCHIVE) != 0
    {
        return Err("특수 속성·링크·관리 자료");
    }
    if !matches!(
        r.ext.as_str(),
        "txt"
            | "md"
            | "pdf"
            | "hwp"
            | "hwpx"
            | "docx"
            | "xlsx"
            | "pptx"
            | "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "bmp"
            | "gif"
            | "mp3"
            | "flac"
            | "wav"
            | "mp4"
            | "mkv"
            | "mov"
            | "zip"
            | "7z"
            | "iso"
    ) {
        return Err("자동 선택 미지원 형식");
    }
    if [
        "onedrive",
        "dropbox",
        "google drive",
        "icloud",
        "syncthing",
        "동기화",
    ]
    .iter()
    .any(|s| r.key.contains(s))
    {
        return Err("동기화 위치");
    }
    let f = r.reader().map_err(|_| "파일이 바뀌었거나 잠김")?;
    if !ntfs(&f) || !streams_ok(&f) {
        return Err("NTFS·추가 스트림 확인 필요");
    }
    Ok(())
}

#[derive(Default)]
pub struct Groups {
    pub same: Vec<Vec<usize>>,
    pub bad: HashSet<usize>,
    empty: Vec<usize>,
    aliases: Vec<usize>,
    single: Vec<usize>,
}

pub fn group(
    rows: &Rows,
    found: &[usize],
    c: &Control,
    hash_fn: fn(&Entry, bool, &Control) -> std::io::Result<Digest>,
) -> Result<Groups, String> {
    let mut g = Groups::default();
    let mut sizes = BTreeMap::<u64, Vec<usize>>::new();
    let mut seen = HashSet::new();
    for &i in found {
        let r = &rows[i];
        if !seen.insert(r.meta.id) {
            g.aliases.push(i)
        } else if r.meta.size == 0 {
            g.empty.push(i)
        } else if restricted(r) {
            g.bad.insert(i);
        } else {
            sizes.entry(r.meta.size).or_default().push(i)
        }
    }
    for (n, bucket) in sizes.into_iter().rev() {
        let mut buckets = vec![bucket];
        for sample in [true, false] {
            if sample && n < 256 * 1024 {
                continue;
            }
            let mut next = vec![];
            for ids in buckets {
                if ids.len() < 2 {
                    g.single.extend(ids);
                    continue;
                }
                let mut by = BTreeMap::<Digest, Vec<usize>>::new();
                for i in ids {
                    if !c.tick(0) {
                        return Err("취소".into());
                    }
                    match hash_fn(&rows[i], sample, c) {
                        Ok(d) => by.entry(d).or_default().push(i),
                        Err(_) => {
                            g.bad.insert(i);
                        }
                    }
                }
                next.extend(by.into_values())
            }
            buckets = next;
        }
        for ids in buckets {
            let mut sets: Vec<Vec<usize>> = vec![];
            let mut failed = false;
            'item: for &i in &ids {
                if !c.tick(0) {
                    return Err("취소".into());
                }
                for set in &mut sets {
                    match equal(&rows[i], &rows[set[0]], c) {
                        Ok(true) => {
                            set.push(i);
                            continue 'item;
                        }
                        Ok(false) => (),
                        Err(_) => {
                            failed = true;
                            break 'item;
                        }
                    }
                }
                sets.push(vec![i])
            }
            if failed {
                g.bad.extend(ids);
                continue;
            }
            for set in sets {
                if set.len() > 1 {
                    g.same.push(set)
                } else {
                    g.single.extend(set)
                }
            }
        }
    }
    Ok(g)
}

fn hint(p: &Path) -> bool {
    let s = p.file_stem().unwrap_or_default().to_string_lossy();
    s.contains("복사본")
        || s.contains("사본")
        || s.ends_with(')')
        || s.chars().rev().take_while(char::is_ascii_digit).count() >= 6
}

pub fn build(
    p: &mut Page,
    v: &View,
    found: &[usize],
    rep: &Report,
    c: &Control,
) -> Result<(), String> {
    let plan = v.mode == 31;
    let key = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros();
    let destination = if let Some(dir) = v.destination.as_ref().filter(|_| plan) {
        let path = check_dirs(dir)
            .and_then(|_| std::fs::canonicalize(dir))
            .map_err(|_| "보관 폴더에 연결할 수 없습니다.")?;
        if resolved(&v.roots)
            .iter()
            .any(|(p, _)| p.starts_with(&path) || path.starts_with(p))
            || managed(&path)
        {
            return Err("현재 검사 범위·보호 폴더와 분리된 보관 폴더를 고르세요.".into());
        }
        let f = open(&path, false).map_err(|_| "대상 확인 실패")?;
        if !ntfs(&f) {
            return Err("NTFS 보관 위치만 지원합니다.".into());
        }
        let id = meta(&f).map_err(|_| "대상 볼륨 확인 실패")?.id.0;
        let free = volume(&path).ok_or("여유 공간 확인 실패")?.0;
        Some((path, id, free))
    } else {
        None
    };
    let g = group(&p.rows, found, c, digest)?;
    let mut goal = if v.target.is_empty() {
        None
    } else {
        Some(bytes(&v.target)?)
    };
    if goal == Some(0) {
        goal = None
    }
    let valid =
        rep.ids.len() == v.roots.iter().filter(|(_, r)| *r != Role::Skip).count() && rep.valid();
    if !valid && plan {
        return Err("범위가 바뀌었습니다. 보호 폴더를 다시 연결하고 검사하세요.".into());
    }
    let mut proposals = vec![];
    let mut all = vec![];
    let mut copies = 0;
    let mut members = 0;
    let rows = &p.rows;
    let data = |i: usize, kind: String, detail: String, group: usize| Line {
        index: Some(i),
        size: rows[i].meta.size,
        kind,
        detail,
        group,
        ..Default::default()
    };
    for (idx, set) in g.same.iter().enumerate() {
        let group = idx + 1;
        members += set.len();
        copies += set.len() - 1;
        let protected: Vec<_> = set
            .iter()
            .copied()
            .filter(|&i| rows[i].role == Role::Protect)
            .collect();
        let mut keep = protected.clone();
        for &i in set {
            if v.keep.contains(&rows[i].path) && !keep.contains(&i) {
                keep.push(i)
            }
        }
        let volumes: HashSet<_> = keep.iter().map(|&i| rows[i].meta.id.0).collect();
        let reason = if !valid {
            Some("보호 범위 연결 확인")
        } else if set.iter().any(|&i| v.omit.contains(&rows[i].path)) {
            Some("사용자가 그룹 제외")
        } else if keep.is_empty() {
            Some("정리 범위 안에서만 중복 · 남길 파일 지정 필요")
        } else if set.iter().any(|&i| rows[i].ext != rows[set[0]].ext) {
            Some("확장자가 다릅니다")
        } else if v.two && volumes.len() < 2 {
            Some("남길 볼륨이 두 개 미만")
        } else {
            keep.iter().find_map(|&i| eligible(&rows[i]).err())
        };
        for &i in set {
            let r = &rows[i];
            let reason = reason.or_else(|| eligible(r).err());
            let kind = if r.role == Role::Protect {
                "보호"
            } else if keep.contains(&i) {
                "남길 파일"
            } else if reason.is_some() {
                "확인 필요"
            } else {
                "정리 후보"
            };
            let mut why = format!(
                "{}개가 주 데이터 끝까지 일치\r\n{}",
                set.len(),
                reason.unwrap_or(if protected.is_empty() {
                    "직접 지정한 보존본"
                } else {
                    "보호 폴더에도 있는 사본"
                })
            );
            if hint(&r.path) {
                why += "\r\n사본 이름 추정 · 판정 근거에서 제외"
            }
            if let Some(&j) = keep.first() {
                why += &format!(
                    "\r\n보존 {}개 · {}개 볼륨\r\n{}",
                    keep.len(),
                    volumes.len(),
                    show(&rows[j].path)
                );
                if keep.len() == 1 {
                    why += "\r\n주의 · 한 사본만 남을 수 있습니다."
                }
            }
            let line = data(i, format!("{group} · {kind}"), why, group);
            if kind == "정리 후보" {
                proposals.push(line.clone())
            }
            all.push(line)
        }
    }
    proposals.sort_by_key(|l| std::cmp::Reverse(rows[l.index.unwrap()].meta.alloc));
    let mut transfer = 0u64;
    let mut source_alloc = 0u64;
    let mut sum = 0;
    let mut by_drive = BTreeMap::new();
    let mut chosen = vec![];
    for mut l in proposals {
        if goal.is_some_and(|n| sum >= n) {
            break;
        }
        let r = &rows[l.index.unwrap()];
        sum += r.meta.alloc;
        *by_drive
            .entry(show(&r.path).chars().take(2).collect::<String>())
            .or_insert(0) += r.meta.alloc;
        let base = if let Some((dir, id, _)) = &destination {
            if *id != r.meta.id.0 {
                transfer += r.meta.size;
                source_alloc += r.meta.alloc
            }
            dir.clone()
        } else {
            r.path.parent().unwrap().join(".finder-vault")
        };
        let dst = base.join(format!(
            "{}-{}-{}",
            key,
            chosen.len() + 1,
            r.path.file_name().unwrap_or_default().to_string_lossy()
        ));
        let conflict = match dst.try_exists() {
            Ok(false) => "현재 동명 파일 없음",
            Ok(true) => "충돌 · 이동 불가",
            Err(_) => "확인 필요",
        };
        l.detail += &format!(
            "\r\n대상 ID {:x?}\r\n예정 위치 · {}\r\n{conflict}\r\n권한·동기화 확인 필요. 원래 자리가 비어야 복원 가능.",
            r.meta.id,
            show(&dst)
        );
        chosen.push(l)
    }
    let n = chosen.len();
    let missing = goal.unwrap_or(0).saturating_sub(sum);
    let base = format!(
        "{}그룹 · {}파일 · 최대 사본 {} · 미확인 {} · 일치본 미발견 {}",
        g.same.len(),
        members,
        copies,
        g.bad.len(),
        g.single.len()
    );
    p.summary = if plan {
        format!("선택 {n}개 · 할당 {sum} B · 즉시 확보 0 B · 후보 부족 {missing} B")
    } else {
        format!("{base} · 후보 {n}개")
    };
    p.note = format!(
        "{}\r\n\r\n{}\r\n\r\n같은 볼륨에 보관하면 지금 확보되는 공간은 0바이트입니다. 다른 드라이브도 독립 백업을 보장하지 않습니다.\r\n\r\n실제 이동 잠금 · 동기화 및 보안 정보 미검증",
        base, p.summary
    );
    if plan {
        p.note = format!(
            "계획 {key} · v1\r\n범위 {}곳 · 미리보기 전용\r\n{}\r\n{}",
            v.roots.len(),
            by_drive
                .iter()
                .map(|(k, n)| format!("{k} {n} B"))
                .collect::<Vec<_>>()
                .join("\r\n"),
            p.note
        );
        if let Some((dir, _, free)) = destination {
            let lacking = transfer.saturating_sub(free);
            p.summary = format!(
                "선택 {n}개 · 원본 할당 {source_alloc} B · 이관 본문 {transfer} B · 부족 최소 {lacking} B"
            );
            p.note = format!(
                "계획 {key} · v1\r\n{}\r\n여유 {free} B\r\n{}\r\n\r\n검증 뒤 원본 경로를 제거하는 방식입니다. 보호본 외에 보관본이 추가됩니다. 같은 볼륨의 즉시 확보량은 0입니다. 다른 볼륨은 할당 방식에 따라 실제 여유량과 장치 전체 순변화를 확정할 수 없습니다.\r\n실제 이관 잠금",
                show(&dir),
                p.summary
            );
        }
        p.items = chosen;
    } else {
        p.note = format!(
            "{}\r\n\r\n보호본이 없는 그룹은 남길 파일을 지정해야 합니다. ‘왜 같나요?’에서 검사 범위를 확인하세요.\r\n\r\n실제 이동 잠금",
            p.summary
        );
        for (list, kind, why) in [
            (
                g.single,
                "일치본 미발견",
                "선택 범위에서만 확인 · 큰 파일은 백업을 검토하세요.",
            ),
            (
                g.bad.into_iter().collect(),
                "미확인",
                "관리 자료 또는 읽기·변경 오류",
            ),
            (g.aliases, "공용 링크", "같은 물리 파일 · 자동 선택 제외"),
            (g.empty, "빈 파일", "0바이트 · 자동 선택 제외"),
        ] {
            for i in list {
                all.push(data(i, kind.into(), why.into(), 0))
            }
        }
        if v.mode == 42 {
            all.retain(|l| {
                l.kind == "일치본 미발견"
                    && l.size >= 1 << 20
                    && l.index.is_some_and(|i| rows[i].meta.links == 1)
            });
            p.summary = format!("1MiB 이상 · 선택 범위에 일치본 미발견 {}개", all.len());
            p.note = "검사 범위 밖과 미확인 항목에는 사본이 있을 수 있습니다.".into();
        }
        p.items = all;
    }
    if !rep.valid() {
        return Err("검사 중 연결 변경 · 다시 검사하세요.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{collect, sandbox};
    use std::{fs, sync::Arc};
    fn collision(_: &Entry, _: bool, _: &Control) -> std::io::Result<Digest> {
        Ok([0; 32])
    }
    #[test]
    fn d01_d02() {
        let p = sandbox();
        let mut b = vec![1u8; 300000];
        fs::write(p.join("x.txt"), &b).unwrap();
        fs::write(p.join("y.txt"), &b).unwrap();
        b[10000] = 2;
        fs::write(p.join("z.txt"), &b).unwrap();
        let (rows, _) = collect(&vec![(p, Role::Target)]);
        for func in [digest, collision] {
            let g = group(&rows, &[0, 1, 2], &Control::default(), func).unwrap();
            assert_eq!(g.same.len(), 1);
            assert_eq!(g.same[0].len(), 2);
            assert_eq!(rows[g.single[0]].name, "z.txt");
        }
    }
    #[test]
    fn d03_d04_d06_d07() {
        let p = sandbox();
        let a = p.join("A");
        let b = p.join("B");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let roots = vec![(a.clone(), Role::Target), (b.clone(), Role::Protect)];
        for dir in [&a, &b] {
            for name in ["a.txt", "b.txt"] {
                fs::write(dir.join(name), [3; 10000]).unwrap()
            }
        }
        fs::write(a.join("empty.txt"), "").unwrap();
        fs::write(a.join("link.txt"), "ab").unwrap();
        fs::hard_link(a.join("link.txt"), b.join("link.txt")).unwrap();
        let (rows, rep) = collect(&roots);
        let mut v = View {
            roots,
            mode: 31,
            col: -1,
            ..Default::default()
        };
        let rows = Arc::new(rows);
        let run = |v: &View| render(rows.clone(), &rep, v, &Control::default()).unwrap();
        let page = run(&v);
        assert_eq!(page.items.len(), 2, "{}", page.summary);
        assert!(
            page.items
                .iter()
                .all(|l| page.file(l).unwrap().role == Role::Target)
        );
        assert_eq!(measure(&rows, &[0, 1, 2, 3, 4, 5, 6]).logical, 40002);
        v.destination = Some(b.clone());
        assert!(render(rows.clone(), &rep, &v, &Control::default()).is_err());
        let dest = p.join("archive");
        fs::create_dir(&dest).unwrap();
        v.destination = Some(dest);
        assert_eq!(run(&v).items.len(), 2);
        v.destination = None;
        v.two = true;
        assert!(run(&v).items.is_empty());
        v.two = false;
        v.target = "1KiB".into();
        assert_eq!(run(&v).items.len(), 1);
        v.target.clear();
        let f = b.join("a.txt");
        let modified = fs::metadata(&f).unwrap().modified().unwrap();
        fs::rename(&f, p.join("old")).unwrap();
        fs::write(&f, [2; 10000]).unwrap();
        File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        let old = rows.iter().find(|r| r.path == f).unwrap();
        assert!(old.reader().is_err());
        fs::rename(&b, p.join("offline")).unwrap();
        assert!(render(rows.clone(), &rep, &v, &Control::default()).is_err());
    }
    #[test]
    fn d03_streams_extensions_and_manual() {
        let p = sandbox();
        for name in ["a.txt", "b.txt"] {
            fs::write(p.join(name), "x").unwrap()
        }
        let mut v = View {
            roots: vec![(p.clone(), Role::Target)],
            mode: 31,
            col: -1,
            ..Default::default()
        };
        let count = |v: &View| {
            let (rows, r) = collect(&v.roots);
            render(Arc::new(rows), &r, v, &Control::default())
                .unwrap()
                .items
                .len()
        };
        assert_eq!(count(&v), 0);
        v.keep.insert(p.join("a.txt"));
        assert_eq!(count(&v), 1);
        fs::write(p.join("b.txt:note"), "ads").unwrap();
        assert_eq!(count(&v), 0);
        fs::write(p.join("c.pdf"), "x").unwrap();
        assert_eq!(count(&v), 0);
    }
}
