//! 경로 없이 바이트만 전달한다. 자식에 제한을 적용하기 전까지 본문을 보내지 않는다.
use super::*;
use crate::scan::{Entry, meta};
use std::{
    io::Write,
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Child, Command, Stdio},
    ptr::null,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::JobObjects::*,
};

const BAD: &str = "분석기 응답 오류";
const IO: &str = "읽기 실패 또는 파일 변경";
const LIMIT: usize = 4 << 20;

fn put(v: &mut Vec<u8>, s: &str) {
    v.extend_from_slice(&(s.len() as u32).to_le_bytes());
    v.extend_from_slice(s.as_bytes())
}
fn wire(doc: &Document) -> Vec<u8> {
    let mut v = vec![1, doc.partial as u8];
    put(&mut v, &doc.scope);
    v.extend_from_slice(&(doc.assets.len() as u32).to_le_bytes());
    for asset in &doc.assets {
        v.extend_from_slice(asset)
    }
    for (k, t) in &doc.blocks {
        put(&mut v, k);
        put(&mut v, t)
    }
    v
}
pub fn child(kind: &str) {
    let mut b = vec![];
    if std::io::stdin()
        .take(MAX_FILE as u64 + 1)
        .read_to_end(&mut b)
        .is_err()
    {
        return;
    }
    let out = match parse(kind, &b) {
        Ok(d) => wire(&d),
        Err(s) => {
            let mut v = vec![0];
            put(&mut v, s);
            v
        }
    };
    let _ = std::io::stdout().write_all(&out);
}
fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (part, rest) = b.split_at_checked(n).ok_or(BAD)?;
    *b = rest;
    Ok(part)
}
fn len(b: &mut &[u8]) -> Result<usize> {
    Ok(u32::from_le_bytes(take(b, 4)?.try_into().unwrap()) as usize)
}
fn string(b: &mut &[u8]) -> Result<String> {
    let n = len(b)?;
    String::from_utf8(take(b, n)?.to_vec()).map_err(|_| BAD)
}
fn unpack(mut b: &[u8]) -> std::result::Result<Document, String> {
    match take(&mut b, 1)?[0] {
        0 => return Err(string(&mut b)?),
        1 => (),
        _ => return Err(BAD.into()),
    }
    let mut doc = Document {
        partial: take(&mut b, 1)?[0] != 0,
        scope: string(&mut b)?,
        ..Default::default()
    };
    let n = len(&mut b)?;
    if n > 512 {
        return Err(BAD.into());
    }
    for _ in 0..n {
        doc.assets.push(take(&mut b, 32)?.try_into().unwrap())
    }
    while !b.is_empty() {
        let kind = string(&mut b)?;
        doc.push(&kind, string(&mut b)?)?;
    }
    if !doc.has_text() {
        return Err(BAD.into());
    }
    Ok(doc)
}
pub(crate) struct Job(HANDLE);
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub(crate) fn restrict(child: &Child, visual: bool) -> Result<Job> {
    if visual {
        bound(child, 384 << 20, 100_000_000)
    } else {
        bound(child, 192 << 20, 30_000_000)
    }
}
fn bound(child: &Child, memory: usize, time: u64) -> Result<Job> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_PROCESS_MEMORY
        | JOB_OBJECT_LIMIT_PROCESS_TIME
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
    limits.BasicLimitInformation.ActiveProcessLimit = 1;
    limits.BasicLimitInformation.PerProcessUserTimeLimit = time as i64;
    limits.ProcessMemoryLimit = memory;
    unsafe {
        let job = Job(CreateJobObjectW(null(), null()));
        if job.0.is_null()
            || SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
            ) == 0
            || AssignProcessToJobObject(job.0, child.as_raw_handle()) == 0
        {
            return Err("격리 제한을 설정할 수 없음");
        }
        Ok(job)
    }
}
pub(super) fn read(r: &Entry, c: &Control) -> std::result::Result<Document, String> {
    let input = load(r, c, MAX_FILE)?;
    let data = run(input, c, "--read-document", &r.ext, LIMIT)?;
    r.reader().map_err(|_| IO)?;
    unpack(&data)
}
pub(crate) fn load(r: &Entry, c: &Control, max: usize) -> std::result::Result<Vec<u8>, String> {
    if r.meta.size > max as u64 {
        return Err(format!("파일 {}MiB 초과", max >> 20));
    }
    if r.sensitive() {
        return Err("민감한 위치 · 본문 검사 제외".into());
    }
    let mut f = r.reader().map_err(|_| IO)?;
    let mut input = Vec::with_capacity(r.meta.size as usize);
    let mut block = [0; 32768];
    loop {
        let n = f.read(&mut block).map_err(|_| IO)?;
        if n == 0 {
            break;
        }
        if !c.tick(n) {
            return Err("취소".into());
        }
        if input.len() + n > max {
            return Err(IO.into());
        }
        input.extend_from_slice(&block[..n])
    }
    if input.len() as u64 != r.meta.size || meta(&f).ok() != Some(r.meta) {
        return Err(IO.into());
    }
    Ok(input)
}
pub(crate) fn run(
    input: Vec<u8>,
    c: &Control,
    action: &str,
    kind: &str,
    limit: usize,
) -> std::result::Result<Vec<u8>, String> {
    let executable = std::env::current_exe().map_err(|_| BAD)?;
    #[cfg(test)]
    let executable = if crate::check::EVALUATING.get() {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release/HackNyangFinder.exe")
    } else {
        executable
    };
    let mut child = Command::new(executable)
        .args([action, kind])
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "분석기 시작 실패")?;
    let visual = action == "--visual";
    let _job = match restrict(&child, visual) {
        Ok(job) => job,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.into());
        }
    };
    let mut pipe = child.stdin.take().ok_or(BAD)?;
    let output = child.stdout.take().ok_or(BAD)?;
    let writer = thread::spawn(move || pipe.write_all(&input));
    let reader = thread::spawn(move || {
        let mut bytes = vec![];
        output
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let start = Instant::now();
    let result = loop {
        if start.elapsed() > Duration::from_secs(if visual { 16 } else { 6 })
            || c.stop.load(std::sync::atomic::Ordering::Relaxed)
        {
            let _ = child.kill();
            let _ = child.wait();
            break Err("취소 또는 분석 시간 제한 초과");
        }
        match child.try_wait() {
            Ok(Some(x)) if x.success() => break Ok(()),
            Ok(Some(_)) => break Err("분석기 종료 · 손상 또는 자원 제한"),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(BAD);
            }
            _ => thread::sleep(Duration::from_millis(5)),
        }
    };
    let write = writer.join();
    let read = reader.join();
    result?;
    write.map_err(|_| BAD)?.map_err(|_| BAD)?;
    let data = read.map_err(|_| BAD)?.map_err(|_| BAD)?;
    if data.len() > limit {
        return Err(IO.into());
    }
    Ok(data)
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtResumeProcess(process: HANDLE) -> i32;
}
pub enum Trouble {
    Stopped,
    Slow,
    Died,
}
/// 읽기 전용 파일 핸들 하나를 자식의 표준 입력으로 넘긴다. 자식은 경로를 모른다.
pub(crate) fn ask(
    input: std::fs::File,
    action: &str,
    kind: &str,
    limit: usize,
    seconds: u64,
    stop: &dyn Fn() -> bool,
) -> std::result::Result<Vec<u8>, Trouble> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Threading::*;
    let exe = std::env::current_exe().map_err(|_| Trouble::Died)?;
    // 제한을 걸기 전에는 한 명령도 실행하지 않도록 멈춘 채로 만든다.
    let mut child = Command::new(exe)
        .args([action, kind])
        .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS | CREATE_SUSPENDED)
        .stdin(Stdio::from(input))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Trouble::Died)?;
    let end = |child: &mut Child| {
        let _ = child.kill();
        let _ = child.wait();
    };
    let Ok(_job) = bound(&child, 640 << 20, seconds * 10_000_000 / 2) else {
        end(&mut child);
        return Err(Trouble::Died);
    };
    if unsafe { NtResumeProcess(child.as_raw_handle()) } < 0 {
        end(&mut child);
        return Err(Trouble::Died);
    }
    let Some(output) = child.stdout.take() else {
        end(&mut child);
        return Err(Trouble::Died);
    };
    let reader = thread::spawn(move || {
        let mut bytes = vec![];
        output
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let start = Instant::now();
    let result = loop {
        if stop() {
            end(&mut child);
            break Err(Trouble::Stopped);
        }
        if start.elapsed().as_secs() >= seconds {
            end(&mut child);
            break Err(Trouble::Slow);
        }
        match child.try_wait() {
            Ok(Some(x)) if x.success() => break Ok(()),
            Ok(None) => unsafe {
                // 끝나는 즉시 깨어난다. 짧게 나눠 기다려 취소도 바로 본다.
                WaitForSingleObject(child.as_raw_handle(), 50);
            },
            _ => {
                end(&mut child);
                break Err(Trouble::Died);
            }
        }
    };
    let data = reader.join();
    result?;
    match data {
        Ok(Ok(d)) if d.len() <= limit => Ok(d),
        _ => Err(Trouble::Died),
    }
}

#[cfg(test)]
#[test]
fn malformed_reply() {
    for bad in [&[][..], &[1, 0, 255, 255, 255, 255], &[0, 0]] {
        assert!(unpack(bad).is_err())
    }
}
