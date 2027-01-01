//! 변환냥 v1. 승인 목록에 고정한 빌드만 실행한다. 검색 시작 경로에서는 호출하지 않는다.
use crate::{digest, docs::worker, scan::*};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::Storage::FileSystem::*;
const BAD: &str = "변환냥 응답 확인 실패 · 결과 폴더를 확인하세요.";
const OFF: &str = "승인한 변환냥 CLI가 없어 공유 사본과 OCR은 꺼져 있어요.";
const MAX: usize = 256 * 1024;
// 현재 승인을 받은 로컬 변환냥 빌드는 없다. 이름, PATH와 현재 디렉터리는 신뢰하지 않는다.
const APPROVED: &[([u8; 32], &str)] = &[];
type Result<T> = std::result::Result<T, String>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    version: u32,
    id: String,
    event: String,
    count: Option<usize>,
    file: Option<String>,
    files: Option<Vec<String>>,
    code: Option<String>,
    message: Option<String>,
}
#[derive(Debug)]
struct Outcome {
    status: String,
    files: Vec<String>,
}
fn validate(
    raw: &[u8],
    success: bool,
    id: &str,
    preflight: bool,
    allowed: &str,
) -> Result<Outcome> {
    if raw.len() > MAX || !raw.ends_with(b"\n") {
        return Err(BAD.into());
    }
    let mut started = false;
    let mut files = vec![];
    let mut status = None;
    for line in std::str::from_utf8(raw).map_err(|_| BAD)?.lines() {
        let r: Reply = serde_json::from_str(line).map_err(|_| BAD)?;
        if r.id != id || r.version != 1 || status.is_some() {
            return Err(BAD.into());
        }
        let error = r.event == "error";
        if !error && (r.code.is_some() || r.message.is_some()) {
            return Err(BAD.into());
        }
        match r.event.as_str() {
            "started"
                if !started
                    && !preflight
                    && r.files.is_none()
                    && r.count.is_none()
                    && r.file.is_none() =>
            {
                started = true
            }
            "committed"
                if started
                    && files.is_empty()
                    && r.count == Some(1)
                    && r.file.as_deref() == Some(allowed)
                    && r.files.is_none() =>
            {
                files.push(allowed.to_string())
            }
            "ok" | "error"
                if success != error
                    && r.files.as_ref() == Some(&files)
                    && r.file.is_none()
                    && r.count.is_none() =>
            {
                if error {
                    let code = r.code.ok_or(BAD)?;
                    if !matches!(
                        code.as_str(),
                        "INVALID_REQUEST" | "PREFLIGHT" | "CONVERSION" | "PARTIAL" | "CANCELLED"
                    ) {
                        return Err(format!("알 수 없는 엔진 오류 · 확정 {}개", files.len()));
                    }
                    status = Some(code)
                } else if preflight || started && files.len() == 1 {
                    status = Some("ok".into())
                } else {
                    return Err(BAD.into());
                }
            }
            _ => return Err(BAD.into()),
        }
    }
    Ok(Outcome {
        status: status.ok_or(BAD)?,
        files,
    })
}
fn drain(stream: impl Read + Send + 'static) -> thread::JoinHandle<std::io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut b = vec![];
        stream.take((MAX + 1) as u64).read_to_end(&mut b)?;
        Ok(b)
    })
}
fn invoke(
    cli: &Path,
    flag: &str,
    request: Option<Vec<u8>>,
    c: &Control,
) -> Result<(Vec<u8>, bool)> {
    if !cli.is_absolute() || request.as_ref().is_some_and(|b| b.len() > 32768) || !c.tick(0) {
        return Err(BAD.into());
    }
    let mut child = Command::new(cli)
        .arg(flag)
        .creation_flags(0x08000000)
        .current_dir(cli.parent().ok_or(BAD)?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| OFF)?;
    let _job = match worker::restrict(&child, true) {
        Ok(job) => job,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.into());
        }
    };
    let out = drain(child.stdout.take().ok_or(BAD)?);
    let err = drain(child.stderr.take().ok_or(BAD)?);
    let mut input = child.stdin.take().ok_or(BAD)?;
    let (cancel, signal) = std::sync::mpsc::sync_channel::<()>(1);
    let send = thread::spawn(move || -> std::io::Result<()> {
        if let Some(line) = request {
            input.write_all(&line)?;
            input.write_all(b"\n")?;
            input.flush()?;
            if signal.recv().is_ok() {
                input.write_all(b"\n")?;
            }
        }
        Ok(())
    });
    let start = Instant::now();
    let mut cancelled = None;
    let code = loop {
        match child.try_wait() {
            Ok(Some(code)) => break Some(code),
            Ok(None) => {
                if c.stop.load(Ordering::Relaxed) && cancelled.is_none() {
                    let _ = cancel.try_send(());
                    cancelled = Some(Instant::now())
                }
                if start.elapsed() < Duration::from_secs(25)
                    && cancelled.is_none_or(|t| t.elapsed() < Duration::from_millis(700))
                {
                    thread::sleep(Duration::from_millis(15));
                    continue;
                }
            }
            Err(_) => (),
        }
        let _ = child.kill();
        let _ = child.wait();
        break None;
    };
    drop(cancel);
    let sent = send.join();
    let data = out.join().map_err(|_| BAD)?.map_err(|_| BAD)?;
    let errors = err.join().map_err(|_| BAD)?.map_err(|_| BAD)?;
    let code = code.ok_or("취소 또는 응답 시간 초과 · 확정 사본은 결과 폴더에서 확인하세요.")?;
    if data.len() > MAX
        || errors.len() > MAX
        || (!matches!(sent, Ok(Ok(()))) && cancelled.is_none())
    {
        return Err(BAD.into());
    }
    Ok((data, code.success()))
}
fn pins(p: &Path) -> Result<Vec<File>> {
    let mut guards = vec![];
    for path in p.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let f = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(
                FILE_FLAG_BACKUP_SEMANTICS
                    | FILE_FLAG_OPEN_REPARSE_POINT
                    | FILE_FLAG_OPEN_NO_RECALL,
            )
            .open(path)
            .map_err(|_| BAD)?;
        if meta(&f).map_err(|_| BAD)?.attrs & FILE_ATTRIBUTE_DIRECTORY == 0 {
            return Err(BAD.into());
        }
        guards.push(f)
    }
    Ok(guards)
}
static SERIAL: AtomicU64 = AtomicU64::new(0);
fn request(cli: &Path, job: &Value, pre: bool, allowed: &str, c: &Control) -> Result<Outcome> {
    let id = format!(
        "finder-{}-{}-{}",
        std::process::id(),
        now(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    );
    let op = if pre { "preflight" } else { "convert" };
    let packet = json!({"version":1,"id":id,"op":op,"job":job});
    let (out, success) = invoke(cli, "--request", Some(packet.to_string().into_bytes()), c)?;
    validate(&out, success, &id, pre, allowed)
}
pub fn enabled() -> bool {
    !APPROVED.is_empty()
}
pub fn convert(
    r: &Entry,
    cli: &Path,
    parent: &Path,
    ocr_page: Option<u16>,
    roots: &Roots,
    c: &Control,
) -> Result<String> {
    if !enabled() {
        return Err(OFF.into());
    }
    if r.role != Role::Target
        || r.meta.links != 1
        || r.sensitive()
        || !matches!(
            r.ext.as_str(),
            "jpg" | "jpeg" | "png" | "heic" | "heif" | "pdf"
        )
        || r.ext == "pdf" && ocr_page.is_none()
        || ocr_page == Some(0)
    {
        return Err("보호 또는 지원하지 않는 형식·페이지입니다.".into());
    }
    let cli = local(cli).map_err(|_| OFF)?;
    let parent = local(parent).map_err(|_| BAD)?;
    if r.path.to_str().is_none()
        || parent.to_str().is_none()
        || cli.to_str().is_none()
        || r.path.as_os_str().len() > 20000
    {
        return Err(BAD.into());
    }
    if cli.file_name().is_none_or(|s| s != "converter-cli.exe")
        || excluded(&parent)
        || roots.iter().any(|(p, _)| parent.starts_with(p))
    {
        return Err("입력 범위 밖의 새 사본 위치를 선택하세요.".into());
    }
    let _a = pins(cli.parent().ok_or(OFF)?)?;
    let _b = pins(&parent)?;
    let _d = pins(r.path.parent().ok_or(BAD)?)?;
    let original = r.reader().map_err(|_| "원본 변경 · 다시 선택하세요.")?;
    let mut engine = open(&cli, true).map_err(|_| OFF)?;
    let hash = digest::hash(&mut engine, c).map_err(|_| OFF)?;
    let version = APPROVED.iter().find(|v| v.0 == hash).ok_or(OFF)?.1;
    let probe = |flag| -> Result<String> {
        let (data, success) = invoke(&cli, flag, None, c)?;
        if !success {
            return Err(OFF.into());
        }
        String::from_utf8(data).map_err(|_| BAD.into())
    };
    if probe("--version")?.trim() != format!("HackNyang Converter {version}") {
        return Err(OFF.into());
    }
    let caps: Value = serde_json::from_str(&probe("--capabilities")?).map_err(|_| BAD)?;
    let format = if ocr_page.is_some() { "txt" } else { "jpg" };
    let src = if r.ext == "jpeg" { "jpg" } else { &r.ext };
    let pair = format!("{src}>{format}");
    if caps["version"] != 1
        || caps["product"] != version
        || !caps["directions"]
            .as_array()
            .is_some_and(|a| a.iter().any(|d| d == &pair))
    {
        return Err("이 변환은 지원하지 않아요.".into());
    }
    if ocr_page.is_some() && probe("--ocr")?.trim().is_empty() {
        return Err("로컬 OCR 언어 미설치".into());
    }
    let mut available = 0u64;
    if unsafe {
        GetDiskFreeSpaceExW(
            wide(&parent).as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
        || available < 64 << 20
    {
        return Err("결과 폴더에 64MiB 이상 여유가 있는지 확인하세요.".into());
    }
    let dir = parent.join(format!(
        "Finder-{}-{}",
        now(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&dir).map_err(|_| "새 폴더 생성 실패")?;
    let _out = pins(&dir)?;
    let target = dir.join(format!("copy.{format}"));
    let allowed = show(&target);
    let job = json!({"inputs":[show(&r.path)],"dir":show(&dir),"name":"copy","to":format,"ocr":ocr_page.is_some(),"ocr_pages":ocr_page.map(|p|p.to_string()).unwrap_or_default(),"longest":2048,"quality":90,"keep_exif":false,"keep_icc":false});
    let pre = request(&cli, &job, true, &allowed, c)?;
    if pre.status != "ok"
        || meta(&original).ok() != Some(r.meta)
        || std::fs::read_dir(&dir).map_err(|_| BAD)?.next().is_some()
    {
        return Err("사전 확인 실패 · 원본과 결과 위치를 다시 확인하세요.".into());
    }
    let result = request(&cli, &job, false, &allowed, c)?;
    if result.files.is_empty() {
        return Err(format!("변환 실패 · {} · 확정 0개", result.status));
    }
    let f = open(&target, true).map_err(|_| BAD)?;
    let m = meta(&f).map_err(|_| BAD)?;
    if m.links != 1 || m.size == 0 || m.size > 32 << 20 {
        return Err("사본 1개 확정 · 검증 한도 초과 또는 링크 미확인".into());
    }
    let mut message = format!("{} · 원본 변경 0 · 사본 생성 1 · {allowed}", result.status);
    if ocr_page.is_some() {
        let mut bytes = Vec::new();
        f.take(65536).read_to_end(&mut bytes).map_err(|_| BAD)?;
        message += &format!(
            "\r\nOCR 후보 · 숫자와 명령은 원본 대조 필요\r\n{}",
            String::from_utf8_lossy(&bytes)
        );
    } else {
        let mut bytes = Vec::new();
        f.take(32 << 20).read_to_end(&mut bytes).map_err(|_| BAD)?;
        let data = worker::run(bytes, c, "--visual", "thumb-jpg", 256 * 256 * 4 + 73)?;
        if !crate::visual::valid_copy(&data) {
            return Err("사본 1개 확정 · JPEG 재개방 실패".into());
        }
        message += "\r\nJPEG 재개방 확인 · 위치 제거 미확인 · 사진 속 얼굴과 글자는 남을 수 있어요."
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "독립적으로 Rust 모의 자식 빌드 후 실제 두 파이프로 시험"]
    fn pipes08() {
        let exe = crate::check::sandbox().join("mock.exe");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/mock08.rs");
        assert!(
            Command::new("rustc")
                .arg("--edition=2024")
                .arg(source)
                .arg("-o")
                .arg(&exe)
                .status()
                .unwrap()
                .success()
        );
        let run =
            |case: &str, pre, c: &Control| request(&exe, &json!({"case":case}), pre, "copy.jpg", c);
        let c = Control::default();
        assert_eq!(run("failed", true, &c).unwrap().status, "ok");
        for (case, want, n) in [
            ("done", "ok", 1),
            ("failed", "CONVERSION", 0),
            ("partial", "PARTIAL", 1),
        ] {
            let result = run(case, false, &c).unwrap();
            assert_eq!((result.status.as_str(), result.files.len()), (want, n));
        }
        assert!(run("flood", false, &c).is_err());
        for case in ["cancel", "hang"] {
            let c = Control::default();
            let stopper = c.clone();
            let signal = thread::spawn(move || {
                thread::sleep(Duration::from_millis(300));
                stopper.cancel();
            });
            let clock = Instant::now();
            let result = run(case, false, &c);
            signal.join().unwrap();
            assert!(clock.elapsed() < Duration::from_secs(3));
            if case == "cancel" {
                assert_eq!(result.unwrap().status, "CANCELLED");
            } else {
                assert!(result.unwrap_err().contains("시간 초과"));
            }
        }
    }
    #[test]
    fn f27_f28_f29() {
        assert!(!enabled());
        let start = "{\"version\":1,\"id\":\"a\",\"event\":\"started\"}\n";
        let file = "{\"version\":1,\"id\":\"a\",\"event\":\"committed\",\"file\":\"copy.jpg\",\"count\":1}\n";
        let ok = "{\"version\":1,\"id\":\"a\",\"event\":\"ok\",\"files\":[\"copy.jpg\"]}\n";
        let all = format!("{start}{file}{ok}");
        let check = |s: &str, code| validate(s.as_bytes(), code, "a", false, "copy.jpg");
        assert_eq!(check(&all, true).unwrap().files.len(), 1);
        assert!(check(&all, false).is_err());
        for bad in [
            format!("{start}{file}{file}{ok}"),
            all.replace("copy.jpg", "../copy.jpg"),
            all.replace("\"a\"", "\"b\""),
            all.replace("\"version\":1", "\"version\":1,\"version\":1"),
            format!("{file}{start}{ok}"),
            "{".repeat(MAX + 1),
        ] {
            assert!(check(&bad, true).is_err())
        }
        let partial = all.replace("\"ok\"", "\"error\",\"code\":\"PARTIAL\"");
        assert_eq!(check(&partial, false).unwrap().files, ["copy.jpg"]);
    }
}
