//! 문서 검색과 비교는 같은 읽기 전용 추출기를 쓴다.
mod legacy;
pub mod lesson;
mod package;
mod paper;
mod pdf;
pub mod related;
pub mod text;
mod view;
pub(crate) mod worker;

use crate::{
    digest::{Digest, hash},
    scan::Control,
};
use std::io::Read;

pub use view::render;
pub use worker::child;
type Result<T> = std::result::Result<T, &'static str>;
const MAX_FILE: usize = 16 << 20;
const MAX_TEXT: usize = 2 << 20;
const MAX_BLOCKS: usize = 50000;

#[derive(Default, Debug)]
struct Document {
    scope: String,
    blocks: Vec<(String, String)>,
    assets: Vec<Digest>,
    size: usize,
    partial: bool,
}
impl Document {
    fn push(&mut self, kind: &str, text: String) -> Result<()> {
        self.size += text.len() + kind.len();
        if self.size > MAX_TEXT || self.blocks.len() >= MAX_BLOCKS || text.contains('\0') {
            return Err("본문 크기·구조 제한 초과");
        }
        self.blocks.push((kind.to_owned(), text));
        Ok(())
    }
    fn cells(&self) -> usize {
        self.blocks.iter().filter(|(k, _)| k == "tc").count()
    }
    fn asset(&mut self, bytes: &[u8]) -> Result<()> {
        if self.assets.len() >= 512 {
            return Err("첨부 개수 초과");
        }
        self.assets
            .push(hash(&mut &bytes[..], &Control::default()).map_err(|_| "첨부 확인 실패")?);
        Ok(())
    }
    fn has_text(&self) -> bool {
        self.blocks.iter().any(|(_, s)| !s.trim().is_empty())
    }
}
fn inflate(input: &[u8], limit: usize, zlib: bool) -> Result<Vec<u8>> {
    decompress(input, limit, zlib, false)
}
fn decompress(input: &[u8], limit: usize, zlib: bool, hwp: bool) -> Result<Vec<u8>> {
    use flate2::{Decompress, FlushDecompress, Status};
    let max = limit.min(input.len() * 150 + 4096).min(12 << 20);
    let mut out = Vec::with_capacity(max + 1);
    let mut decoder = Decompress::new(zlib);
    let status = decoder
        .decompress_vec(input, &mut out, FlushDecompress::Finish)
        .map_err(|_| "압축 데이터 손상")?;
    let tail = &input[decoder.total_in() as usize..];
    // 일부 한컴 저장본은 raw DEFLATE 뒤에 CRC32와 원래 길이를 붙인다.
    let valid_tail = tail.is_empty()
        || (hwp
            && tail.len() == 8
            && tail[..4] == crc32fast::hash(&out).to_le_bytes()
            && tail[4..] == (out.len() as u32).to_le_bytes());
    if status != Status::StreamEnd || !valid_tail || out.len() > max {
        return Err("압축 해제 제한 초과 또는 손상");
    }
    Ok(out)
}
fn parse(kind: &str, data: &[u8]) -> Result<Document> {
    if data.len() > MAX_FILE {
        return Err("문서 16MiB 초과");
    }
    let mut doc = match kind {
        "hwpx" => package::parse(data, true)?,
        "docx" => package::parse(data, false)?,
        "pdf" => pdf::parse(data)?,
        "hwp" => legacy::parse(data)?,
        "txt" | "md" | "htm" | "html" => {
            if data.len() > 8 << 20 {
                return Err("평문 8MiB 초과");
            }
            let mut text = crate::query::decode(data)?;
            let web = matches!(kind, "html" | "htm");
            if web {
                text = lesson::static_text(&text)?;
            }
            let mut d = Document {
                scope: if web {
                    "정적 HTML 글자 · 스크립트와 서식 제외"
                } else {
                    "평문 · 줄 단위"
                }
                .into(),
                ..Default::default()
            };
            for line in text.lines() {
                if !line.is_empty() {
                    d.push("p", line.into())?
                }
            }
            d
        }
        _ => return Err("지원하지 않는 문서"),
    };
    if !doc.has_text() {
        return Err("텍스트 없음 · 그림 또는 스캔 문서일 수 있음");
    }
    doc.assets.sort();
    Ok(doc)
}
