//! 목록과 설정을 이 Windows 사용자만 풀 수 있게 잠근다.
//! 열쇠는 DPAPI가 지키고 내용은 Windows CNG의 AES-256-GCM이 잠근다. 알고리즘은 직접 만들지 않는다.
use crate::{memory::crypt, scan::*};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Security::Cryptography::*, Storage::FileSystem::*};

pub const OVERHEAD: usize = 28;
const KEY: &str = "key.dat";

pub struct Seal(BCRYPT_KEY_HANDLE);
// 키 핸들은 만든 뒤 바뀌지 않으며 CNG가 여러 스레드의 동시 사용을 허용한다.
unsafe impl Send for Seal {}
unsafe impl Sync for Seal {}
impl Drop for Seal {
    fn drop(&mut self) {
        unsafe {
            BCryptDestroyKey(self.0);
        }
    }
}

fn bad() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "저장된 내용이 깨졌거나 바뀜")
}

pub fn random(out: &mut [u8]) -> io::Result<()> {
    let status = unsafe {
        BCryptGenRandom(
            null_mut(),
            out.as_mut_ptr(),
            out.len() as _,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 { Err(bad()) } else { Ok(()) }
}

impl Seal {
    /// 열쇠를 읽는다. 없거나 풀 수 없으면 새로 만들고 두 번째 값이 참이다.
    pub fn open(dir: &Path) -> io::Result<(Self, bool)> {
        let path = dir.join(KEY);
        let old = fs::read(&path)
            .ok()
            .filter(|b| b.len() < 4096)
            .and_then(|b| crypt(&b, false).ok())
            .filter(|k| k.len() == 32);
        if let Some(key) = old {
            return Ok((Self::new(&key)?, false));
        }
        let mut key = [0; 32];
        random(&mut key)?;
        let locked = crypt(&key, true).map_err(io::Error::other)?;
        replace(&path, &locked)?;
        Ok((Self::new(&key)?, true))
    }
    fn new(key: &[u8]) -> io::Result<Self> {
        let mut h = null_mut();
        let status = unsafe {
            BCryptGenerateSymmetricKey(
                BCRYPT_AES_GCM_ALG_HANDLE,
                &mut h,
                null_mut(),
                0,
                key.as_ptr(),
                key.len() as _,
                0,
            )
        };
        if status < 0 { Err(bad()) } else { Ok(Self(h)) }
    }
    fn run(
        &self,
        name: &[u8],
        nonce: &mut [u8],
        tag: &mut [u8],
        data: &mut [u8],
        lock: bool,
    ) -> io::Result<()> {
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as _,
            dwInfoVersion: 1,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: nonce.len() as _,
            pbAuthData: name.as_ptr().cast_mut(),
            cbAuthData: name.len() as _,
            pbTag: tag.as_mut_ptr(),
            cbTag: tag.len() as _,
            pbMacContext: null_mut(),
            cbMacContext: 0,
            cbAAD: 0,
            cbData: 0,
            dwFlags: 0,
        };
        let (input, size, mut done) = (data.as_ptr(), data.len() as u32, 0);
        let info = (&info as *const BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO).cast();
        let status = unsafe {
            if lock {
                BCryptEncrypt(
                    self.0,
                    input,
                    size,
                    info,
                    null_mut(),
                    0,
                    data.as_mut_ptr(),
                    size,
                    &mut done,
                    0,
                )
            } else {
                BCryptDecrypt(
                    self.0,
                    input,
                    size,
                    info,
                    null_mut(),
                    0,
                    data.as_mut_ptr(),
                    size,
                    &mut done,
                    0,
                )
            }
        };
        if status < 0 || done != size {
            return Err(bad());
        }
        Ok(())
    }
    /// 이름은 잠기지 않지만 함께 검증된다. 다른 조각으로 바꿔치기하면 열리지 않는다.
    pub fn lock(&self, name: &[u8], plain: &[u8]) -> io::Result<Vec<u8>> {
        let mut out = vec![0; OVERHEAD + plain.len()];
        out[OVERHEAD..].copy_from_slice(plain);
        let (head, data) = out.split_at_mut(OVERHEAD);
        let (nonce, tag) = head.split_at_mut(12);
        random(nonce)?;
        self.run(name, nonce, tag, data, true)?;
        Ok(out)
    }
    pub fn unlock(&self, name: &[u8], mut sealed: Vec<u8>) -> io::Result<Vec<u8>> {
        if sealed.len() < OVERHEAD {
            return Err(bad());
        }
        let (head, data) = sealed.split_at_mut(OVERHEAD);
        let (nonce, tag) = head.split_at_mut(12);
        self.run(name, nonce, tag, data, false)?;
        sealed.drain(..OVERHEAD);
        Ok(sealed)
    }
    pub fn save(&self, dir: &Path, name: &str, plain: &[u8]) -> io::Result<()> {
        replace(&dir.join(name), &self.lock(name.as_bytes(), plain)?)
    }
    pub fn load(&self, dir: &Path, name: &str, max: u64) -> io::Result<Vec<u8>> {
        let mut f = File::open(dir.join(name))?;
        if f.metadata()?.len() > max {
            return Err(bad());
        }
        let mut data = vec![];
        f.read_to_end(&mut data)?;
        self.unlock(name.as_bytes(), data)
    }
}

/// 새 파일을 끝까지 쓴 뒤에만 이전 파일과 바꾼다. 중간에 꺼져도 이전 내용이 남는다.
pub fn replace(path: &Path, data: &[u8]) -> io::Result<()> {
    let temp = path.with_extension(format!("{}.new", std::process::id()));
    let result = (|| {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&temp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        #[cfg(test)]
        if std::env::var_os("FINDER_TEST_CUT").is_some_and(|v| v == "replace") {
            std::process::exit(83)
        }
        let ok = unsafe {
            MoveFileExW(
                wide(&temp).as_ptr(),
                wide(path).as_ptr(),
                MOVEFILE_WRITE_THROUGH | MOVEFILE_REPLACE_EXISTING,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// 이 사용자만 여는 폴더를 만든다.
pub fn folder(dir: &Path) -> io::Result<()> {
    if let Some(up) = dir.parent() {
        fs::create_dir_all(up)?;
    }
    crate::memory::private_dir(dir).map_err(io::Error::other)?;
    check_dirs(dir)
}

/// 이름 없는 잠금. 같은 저장 위치를 두 창이 함께 쓰지 않게 한다.
pub fn claim(dir: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(dir.join("use.lock"))
}

#[allow(dead_code)]
pub fn digest(data: &[u8]) -> io::Result<[u8; 32]> {
    let mut out = [0; 32];
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            data.as_ptr(),
            data.len() as _,
            out.as_mut_ptr(),
            32,
        )
    };
    if status < 0 { Err(bad()) } else { Ok(out) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swapped_and_damaged_pieces_are_refused() {
        let dir = crate::check::sandbox().join("store");
        folder(&dir).unwrap();
        let (a, fresh) = Seal::open(&dir).unwrap();
        assert!(fresh);
        a.save(&dir, "x.dat", "도커 수업".as_bytes()).unwrap();
        a.save(&dir, "y.dat", "다른 목록".as_bytes()).unwrap();
        let raw = fs::read(dir.join("x.dat")).unwrap();
        assert!(!raw.windows(6).any(|w| w == "도커".as_bytes()));
        drop(a);
        let (b, fresh) = Seal::open(&dir).unwrap();
        assert!(!fresh);
        assert_eq!(b.load(&dir, "x.dat", 999).unwrap(), "도커 수업".as_bytes());
        // 같은 열쇠로 잠근 다른 파일로 바꿔치기해도 열리지 않는다.
        fs::copy(dir.join("y.dat"), dir.join("x.dat")).unwrap();
        assert!(b.load(&dir, "x.dat", 999).is_err());
        for at in 0..raw.len() {
            let mut bad = raw.clone();
            bad[at] ^= 1;
            assert!(b.unlock(b"x.dat", bad).is_err());
        }
        assert!(b.unlock(b"x.dat", raw[..20].to_vec()).is_err());
        // 열쇠를 읽을 수 없으면 새로 만들고 그 사실을 알린다.
        fs::write(dir.join(KEY), b"broken").unwrap();
        let (c, fresh) = Seal::open(&dir).unwrap();
        assert!(fresh && c.load(&dir, "y.dat", 999).is_err());
    }
}
