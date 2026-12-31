//! Windows CNG를 통한 스트리밍 SHA-256.

use crate::scan::{Control, Entry, meta};
use std::{
    io::{self, Read, Seek, SeekFrom},
    ptr::{null, null_mut},
};
use windows_sys::Win32::Security::Cryptography::*;
pub type Digest = [u8; 32];

struct Hash(BCRYPT_HASH_HANDLE);
impl Drop for Hash {
    fn drop(&mut self) {
        unsafe {
            BCryptDestroyHash(self.0);
        }
    }
}

fn check(status: i32) -> io::Result<()> {
    if status < 0 {
        Err(io::Error::other("SHA-256 실패"))
    } else {
        Ok(())
    }
}

impl Hash {
    fn new() -> io::Result<Self> {
        let mut h = null_mut();
        check(unsafe {
            BCryptCreateHash(
                BCRYPT_SHA256_ALG_HANDLE,
                &mut h,
                null_mut(),
                0,
                null(),
                0,
                0,
            )
        })?;
        Ok(Self(h))
    }
    fn add(&self, b: &[u8]) -> io::Result<()> {
        check(unsafe { BCryptHashData(self.0, b.as_ptr(), b.len() as _, 0) })
    }
    fn finish(self) -> io::Result<Digest> {
        let mut d = [0; 32];
        check(unsafe { BCryptFinishHash(self.0, d.as_mut_ptr(), 32, 0) })?;
        Ok(d)
    }
}

pub fn hash(reader: &mut impl Read, c: &Control) -> io::Result<Digest> {
    let h = Hash::new()?;
    let mut b = vec![0; 128 * 1024];
    loop {
        let n = reader.read(&mut b)?;
        if n == 0 {
            break;
        }
        if !c.tick(n) {
            return Err(io::Error::other("취소"));
        }
        h.add(&b[..n])?;
    }
    h.finish()
}

pub fn digest(r: &Entry, sample: bool, c: &Control) -> io::Result<Digest> {
    let mut f = r.reader()?;
    let d = if sample {
        let mut b = [0; 4096];
        let h = Hash::new()?;
        for off in [0, r.meta.size / 2, r.meta.size - 4096] {
            f.seek(SeekFrom::Start(off))?;
            f.read_exact(&mut b)?;
            if !c.tick(b.len()) {
                return Err(io::Error::other("취소"));
            }
            h.add(&b)?
        }
        h.finish()?
    } else {
        hash(&mut f, c)?
    };
    if meta(&f)? != r.meta {
        return Err(io::Error::other("파일 변경"));
    }
    Ok(d)
}

#[test]
fn standard() {
    let d = hash(&mut &b"abc"[..], &Control::default()).unwrap();
    let s = d.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        s,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
