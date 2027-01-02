//! Windows에 맡기는 일. 열기, 폴더에서 보기, 복사, 끌기, 단축키, 알림 영역.

/// 열면 무언가가 실행되는 파일. 첫 Enter에서 한 번 묻는다.
pub fn runs(ext: &str) -> bool {
    matches!(
        ext,
        "exe"
            | "msi"
            | "msix"
            | "msixbundle"
            | "appx"
            | "appxbundle"
            | "bat"
            | "cmd"
            | "com"
            | "ps1"
            | "psm1"
            | "vbs"
            | "vbe"
            | "js"
            | "jse"
            | "wsf"
            | "wsh"
            | "hta"
            | "lnk"
            | "scr"
            | "pif"
            | "cpl"
            | "msc"
            | "reg"
            | "jar"
            | "url"
            | "scf"
            | "inf"
            | "msp"
            | "mst"
            | "application"
            | "appref-ms"
            | "gadget"
            | "chm"
            | "sct"
            | "ws"
            | "py"
            | "pyw"
            | "sh"
            | "library-ms"
            | "search-ms"
            | "settingcontent-ms"
            | "website"
            | "xll"
            | "ppam"
            | "xlam"
            | "ade"
            | "adp"
            | "iqy"
            | "slk"
            | "diagcab"
    )
}

use crate::{list::*, scan::wide};
use std::{
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::*},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{GUID, w},
};

unsafe extern "C" {
    fn fs_pick(owner: HWND, title: *const u16, out: *mut u16, size: u32) -> i32;
    fn fs_reveal(path: *const u16) -> i32;
    fn fs_drag(from: HWND, path: *const u16) -> i32;
    fn fs_copy(path: *const u16) -> i32;
    #[cfg(test)]
    fn fs_data_path(path: *const u16, out: *mut u16, size: u32) -> i32;
}

pub fn pick_folder(owner: HWND, title: &str) -> Option<PathBuf> {
    let mut b = vec![0u16; 32768];
    unsafe { fs_pick(owner, wide(title).as_ptr(), b.as_mut_ptr(), b.len() as _) != 0 }.then(|| {
        let n = b.iter().position(|&c| c == 0).unwrap();
        std::ffi::OsString::from_wide(&b[..n]).into()
    })
}
pub fn drag(from: HWND, p: &Path) -> bool {
    unsafe { fs_drag(from, wide(p).as_ptr()) != 0 }
}
pub fn copy_file(p: &Path) -> bool {
    unsafe { fs_copy(wide(p).as_ptr()) != 0 }
}
pub fn reveal(p: &Path) -> bool {
    unsafe { fs_reveal(wide(p).as_ptr()) != 0 }
}
/// Windows의 기본 방법에 맡긴다. 인터넷에서 받은 파일의 경고도 Windows가 그대로 띄운다.
pub fn open(p: &Path) -> Result<(), u32> {
    let (file, dir) = (wide(p), p.parent().map(wide));
    let mut x = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as _,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: file.as_ptr(),
        lpDirectory: dir.as_ref().map_or(null(), |d| d.as_ptr()),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    unsafe {
        let ready = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _) >= 0;
        AllowSetForegroundWindow(ASFW_ANY);
        let ok = ShellExecuteExW(&mut x) != 0;
        let code = GetLastError();
        if ready {
            CoUninitialize()
        }
        if ok || code == ERROR_CANCELLED {
            Ok(())
        } else {
            Err(code)
        }
    }
}

/// 이름이 문서처럼 보이게 꾸민 실행 파일인지. 이유를 그대로 보여 준다.
pub fn disguise(name: &str) -> Option<String> {
    let (stem, ext) = name.rsplit_once('.')?;
    let ext = ext.to_lowercase();
    if name.chars().any(crate::home::tricky) {
        return Some(format!(
            "이름에 글자 방향을 바꾸거나 보이지 않는 문자가 들어 있어요. 진짜 종류는 {ext}예요."
        ));
    }
    if !runs(&ext) {
        return None;
    }
    if let Some((_, fake)) = stem.trim_end().rsplit_once('.')
        && matches!(
            Kind::of(&fake.trim().to_lowercase()),
            Kind::Document | Kind::Picture | Kind::Video | Kind::Sound | Kind::Bundle
        )
    {
        return Some(format!(
            "이름은 {}처럼 보이지만 진짜 종류는 {ext}예요. 속이는 파일일 수 있어요.",
            fake.trim()
        ));
    }
    stem.contains("      ").then(|| {
        format!("이름 뒤에 빈칸을 길게 넣어 진짜 종류({ext})를 가렸어요. 속이는 파일일 수 있어요.")
    })
}

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let mut p = null_mut();
        let ok = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as _, null_mut(), &mut p) >= 0;
        let out = ok.then(|| {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
                p, n,
            )))
        });
        CoTaskMemFree(p.cast());
        out
    }
}
/// Windows가 알려 주는 진짜 위치. 이름으로 짐작하지 않는다.
#[derive(Clone, Default, Debug)]
pub struct Places(pub Vec<(&'static str, PathBuf)>);
/// 시험에서 실제 폴더 대신 쓰는 곳. `--data`와 함께일 때만 받는다.
pub static STAGE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
impl Places {
    pub fn now() -> Self {
        if let Some(d) = STAGE.get() {
            return Self(
                ["바탕화면", "문서", "다운로드", "사진"]
                    .map(|n| (n, d.join(n)))
                    .into(),
            );
        }
        Self(
            [
                ("바탕화면", &FOLDERID_Desktop),
                ("문서", &FOLDERID_Documents),
                ("다운로드", &FOLDERID_Downloads),
                ("사진", &FOLDERID_Pictures),
            ]
            .into_iter()
            .filter_map(|(n, id)| Some((n, known(id)?)))
            .collect(),
        )
    }
    #[cfg(test)]
    pub fn get(&self, name: &str) -> Option<&PathBuf> {
        self.0.iter().find(|p| p.0 == name).map(|p| &p.1)
    }
    /// `문서 › 수업 › 1월`처럼 읽기 쉬운 위치.
    pub fn say(&self, p: &Path) -> String {
        let best = self
            .0
            .iter()
            .filter(|k| p.starts_with(&k.1))
            .max_by_key(|k| k.1.as_os_str().len());
        let (head, rest) = match best {
            Some((n, root)) => (n.to_string(), p.strip_prefix(root).unwrap()),
            None => {
                let mut c = p.iter();
                let drive = c.next().unwrap_or_default().to_string_lossy().into_owned();
                c.next();
                (drive, c.as_path())
            }
        };
        rest.iter().fold(head, |s, c| {
            s + " › " + &crate::home::clean(&c.to_string_lossy())
        })
    }
}
/// 이 PC에 붙은 디스크.
pub fn drives() -> Vec<PathBuf> {
    if let Some(d) = STAGE.get() {
        return vec![d.join("드라이브")];
    }
    use windows_sys::Win32::Storage::FileSystem::*;
    let bits = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|n| bits >> n & 1 == 1)
        .map(|n| format!("{}:\\", (b'A' + n) as char))
        .filter(|d| unsafe { GetDriveTypeW(wide(d).as_ptr()) } == 3)
        .map(PathBuf::from)
        .collect()
}

pub const KEYS: [(u32, u32, &str); 6] = [
    (MOD_CONTROL | MOD_ALT, b'F' as u32, "Ctrl+Alt+F"),
    (MOD_CONTROL | MOD_ALT, VK_SPACE as u32, "Ctrl+Alt+Space"),
    (MOD_CONTROL | MOD_SHIFT, VK_SPACE as u32, "Ctrl+Shift+Space"),
    (MOD_CONTROL | MOD_ALT, b'S' as u32, "Ctrl+Alt+S"),
    (MOD_CONTROL | MOD_SHIFT, b'F' as u32, "Ctrl+Shift+F"),
    (0, 0, "단축키 안 쓰기"),
];
/// 다른 프로그램이 이미 쓰면 거짓이다. 키보드를 지켜보지 않는다.
pub fn hotkey(h: HWND, n: usize) -> bool {
    let (m, k, _) = KEYS[n.min(KEYS.len() - 1)];
    unsafe {
        UnregisterHotKey(h, 1);
        k == 0 || RegisterHotKey(h, 1, m | MOD_NOREPEAT, k) != 0
    }
}

const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: *const u16 = w!("HackNyangFinder");
pub fn starts_with_windows() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            RUN_NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0
    }
}
pub fn start_with_windows(on: bool) -> bool {
    unsafe {
        if !on {
            return matches!(
                RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME),
                0 | ERROR_FILE_NOT_FOUND
            );
        }
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let line = wide(format!("\"{}\" --quiet", plain(&exe).display()));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            RUN_NAME,
            REG_SZ,
            line.as_ptr().cast(),
            (line.len() * 2) as _,
        ) == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disguised_programs_are_told() {
        for (name, bad) in [
            ("보고서.pdf.exe", true),
            ("보고서.pdf .scr", true),
            ("보고서\u{202e}fdp.exe", true),
            ("사진.jpg                                  .exe", true),
            ("설치.exe", false),
            ("과제.final.pdf", false),
            ("정리.ver2.exe", false),
        ] {
            assert_eq!(disguise(name).is_some(), bad, "{name}");
        }
        for e in ["exe", "msi", "bat", "cmd", "ps1", "vbs", "js", "lnk", "scr"] {
            assert!(runs(e), "{e}")
        }
        assert!(!runs("pdf") && !runs("pptx"));
    }
    #[test]
    fn copied_data_holds_the_file_itself() {
        // 실제 클립보드는 건드리지 않고 같은 자료 개체의 내용만 본다.
        let p = plain(&crate::check::sandbox()).join("끌어 놓기 😺.txt");
        std::fs::write(&p, "x").unwrap();
        let mut b = vec![0u16; 1024];
        unsafe {
            CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
            let n = fs_data_path(wide(&p).as_ptr(), b.as_mut_ptr(), 1024) as usize;
            assert_eq!(std::ffi::OsString::from_wide(&b[..n]), p.as_os_str());
        }
    }
    #[test]
    fn hotkey_conflicts_are_noticed() {
        // 실제로 쓰지 않는 조합을 잠깐 잡았다가 바로 푼다.
        unsafe {
            let (m, k) = (MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_F22 as u32);
            assert!(RegisterHotKey(null_mut(), 7, m, k) != 0);
            assert!(RegisterHotKey(null_mut(), 8, m, k) == 0);
            UnregisterHotKey(null_mut(), 7);
            assert!(RegisterHotKey(null_mut(), 8, m, k) != 0);
            UnregisterHotKey(null_mut(), 8);
        }
    }
    #[test]
    fn autostart_is_written_and_removed() {
        if starts_with_windows() {
            return;
        }
        let on = start_with_windows(true) && starts_with_windows();
        let off = start_with_windows(false);
        assert!(on && off && !starts_with_windows());
    }
    #[test]
    fn places_read_well() {
        let p = Places(vec![("문서", r"C:\Users\u\Documents".into())]);
        assert_eq!(
            p.say(Path::new(r"C:\Users\u\Documents\수업\1월")),
            "문서 › 수업 › 1월"
        );
        assert_eq!(p.say(Path::new(r"D:\자료")), "D: › 자료");
        assert!(Places::now().get("다운로드").is_some());
        assert!(!drives().is_empty());
    }
}
