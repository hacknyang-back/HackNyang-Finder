//! 본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.
//! HWP 5.x. CFB는 컨테이너만 열고, 본문 레코드는 공개 규격에 따라 읽는다.
use super::*;
use std::io::Cursor;

const BAD: &str = "HWP 레코드 손상";
type Storage<'a> = cfb::CompoundFile<Cursor<&'a [u8]>>;
fn stream(
    storage: &mut Storage<'_>,
    name: &str,
    compressed: bool,
    budget: &mut usize,
) -> Result<Vec<u8>> {
    let mut f = storage
        .open_stream(name)
        .map_err(|_| "HWP 필수 스트림 누락")?;
    if f.len() > 12 << 20 {
        return Err("HWP 스트림 제한 초과");
    }
    let mut b = vec![];
    f.read_to_end(&mut b).map_err(|_| BAD)?;
    let out = if compressed {
        decompress(&b, *budget, false, true)?
    } else {
        b
    };
    *budget = budget.checked_sub(out.len()).ok_or("HWP 해제 크기 초과")?;
    Ok(out)
}
fn record<'a>(data: &mut &'a [u8]) -> Result<(u32, &'a [u8])> {
    let word = u32::from_le_bytes(data.get(..4).ok_or(BAD)?.try_into().unwrap());
    let mut size = (word >> 20) as usize;
    *data = &data[4..];
    if size == 4095 {
        size = u32::from_le_bytes(data.get(..4).ok_or(BAD)?.try_into().unwrap()) as usize;
        *data = &data[4..];
    }
    if ((word >> 10) & 1023) > 96 || size > data.len() {
        return Err(BAD);
    }
    let (body, rest) = data.split_at(size);
    *data = rest;
    Ok((word & 1023, body))
}
fn paragraph(bytes: &[u8]) -> Result<String> {
    if !bytes.len().is_multiple_of(2) {
        return Err(BAD);
    }
    let mut units = vec![];
    let mut pos = 0;
    while pos < bytes.len() {
        let ch = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
        pos += 2;
        match ch {
            1..=9 | 11..=12 | 14..=23 => {
                if pos + 14 > bytes.len() {
                    return Err(BAD);
                }
                if ch == 9 {
                    units.push(9)
                }
                pos += 14;
            }
            10 => units.push(10),
            13 => (),
            24 => units.push(45),
            30 | 31 => units.push(32),
            0 | 25..=29 => return Err("지원하지 않는 HWP 제어문자"),
            _ => units.push(ch),
        }
    }
    String::from_utf16(&units).map_err(|_| BAD)
}
pub(super) fn parse(data: &[u8]) -> Result<Document> {
    let mut storage = cfb::CompoundFile::open_strict(Cursor::new(data))
        .map_err(|_| "구형 또는 손상된 HWP 복합 파일")?;
    let mut budget = 32 << 20;
    let h = stream(&mut storage, "FileHeader", false, &mut budget)?;
    if h.len() != 256 || !h.starts_with(b"HWP Document File\0") || h[35] != 5 {
        return Err("HWP 5.x만 지원");
    }
    let flags = u32::from_le_bytes(h[36..40].try_into().unwrap());
    if flags & 0x16 != 0 || flags & (1 << 8) != 0 {
        return Err("암호화·배포용·보호 문서");
    }
    if flags & 8 != 0 {
        return Err("스크립트 포함 HWP 미지원");
    }
    let compressed = flags & 1 != 0;
    let mut doc = Document::default();
    if !storage.is_stream("DocInfo") || !storage.is_storage("BodyText") {
        if storage.is_stream("PrvText") {
            let v = stream(&mut storage, "PrvText", false, &mut budget)?;
            if !v.len().is_multiple_of(2) {
                return Err(BAD);
            }
            let text = String::from_utf16(
                &v.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| u16::from_le_bytes([p[0], p[1]]))
                    .collect::<Vec<_>>(),
            )
            .map_err(|_| BAD)?;
            doc.push("글", text)?;
            doc.partial = true;
            doc.scope = "부분 추출 · HWP 미리보기만 읽음 · 비교 불가".into();
            return Ok(doc);
        }
        return Err("HWP 본문 없음");
    }
    let info = stream(&mut storage, "DocInfo", compressed, &mut budget)?;
    let mut input = info.as_slice();
    let (tag, properties) = record(&mut input)?;
    if tag != 16 || properties.len() < 26 {
        return Err(BAD);
    }
    let count = u16::from_le_bytes([properties[0], properties[1]]);
    if !(1..=128).contains(&count) {
        return Err(BAD);
    }
    let mut records = 0;
    while !input.is_empty() {
        record(&mut input)?;
        records += 1;
        if records > 100000 {
            return Err(BAD);
        }
    }
    for i in 0..count {
        let bytes = stream(
            &mut storage,
            &format!("BodyText/Section{i}"),
            compressed,
            &mut budget,
        )?;
        let mut input = bytes.as_slice();
        doc.push("section", String::new())?;
        let mut paragraph_seen = false;
        while !input.is_empty() {
            records += 1;
            if records > 200000 {
                return Err(BAD);
            }
            let (tag, body) = record(&mut input)?;
            match tag {
                66 if body.len() >= 22 => {
                    doc.push("p", String::new())?;
                    paragraph_seen = true
                }
                66 => return Err(BAD),
                67 if paragraph_seen => doc.push("글", paragraph(body)?)?,
                67 => return Err(BAD),
                72 => doc.push("목록 경계", String::new())?,
                77 => doc.push("tbl", String::new())?,
                _ => (),
            }
        }
        if !paragraph_seen {
            return Err(BAD);
        }
    }
    doc.scope = format!("HWP 5.x · 구역 {count} · 문단/목록 경계 · 표 배치, 첨부 미확인");
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn sample(flags: u32, preview: bool, broken: bool) -> Vec<u8> {
        let mut f = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        let mut h = [0u8; 256];
        h[..17].copy_from_slice(b"HWP Document File");
        h[35] = 5;
        h[36..40].copy_from_slice(&flags.to_le_bytes());
        f.create_stream("FileHeader")
            .unwrap()
            .write_all(&h)
            .unwrap();
        let text = "도커 네트워크"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>();
        if preview {
            f.create_stream("PrvText")
                .unwrap()
                .write_all(&text)
                .unwrap();
        } else {
            let pack = |mut b: Vec<u8>| {
                if flags & 1 == 1 {
                    let mut enc =
                        flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
                    enc.write_all(&b).unwrap();
                    b = enc.finish().unwrap()
                }
                b
            };
            let rec = |n: u32, data: &[u8]| {
                let mut out = (n | ((data.len() as u32) << 20)).to_le_bytes().to_vec();
                out.extend_from_slice(data);
                out
            };
            let mut properties = [0; 26];
            properties[0] = 1;
            f.create_stream("DocInfo")
                .unwrap()
                .write_all(&pack(rec(16, &properties)))
                .unwrap();
            f.create_storage("BodyText").unwrap();
            let mut section = rec(66, &[0; 22]);
            section.extend(rec(67, &text));
            if broken {
                section.pop();
            }
            f.create_stream("BodyText/Section0")
                .unwrap()
                .write_all(&pack(section))
                .unwrap();
        }
        f.into_inner().into_inner()
    }

    #[test]
    fn hwp5_body() {
        for flags in [0, 1] {
            let bytes = sample(flags, false, false);
            let d = parse(&bytes).unwrap();
            if flags == 1 {
                let dir = crate::check::sandbox();
                std::fs::write(dir.join("sample.hwp"), &bytes).unwrap();
                println!("HWP_FIXTURE {}", dir.file_name().unwrap().to_string_lossy());
            }
            assert_eq!(d.blocks.last().unwrap().1, "도커 네트워크");
            assert!(!d.partial);
        }
    }
    #[test]
    fn hwp5_preview_damage_and_protection() {
        assert!(parse(&sample(0, true, false)).unwrap().partial);
        assert!(parse(&sample(1, false, true)).is_err());
        for flags in [2, 4, 8, 16, 256] {
            assert!(parse(&sample(flags, false, false)).is_err());
        }
    }
    #[test]
    fn hwp5_long_size_and_truncated_controls() {
        assert!(record(&mut &[0xff; 8][..]).is_err());
        assert!(paragraph(&[9, 0, 1, 0]).is_err());
        assert!(paragraph(&[0, 0]).is_err());
    }
}
#[test]
fn hwp_trailer_requires_crc_and_size() {
    use std::io::Write;
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
    let sample = b"section";
    z.write_all(sample).unwrap();
    let mut b = z.finish().unwrap();
    b.extend(crc32fast::hash(sample).to_le_bytes());
    b.extend((sample.len() as u32).to_le_bytes());
    assert_eq!(decompress(&b, 128, false, true).unwrap(), sample);
    assert!(inflate(&b, 128, false).is_err());
    for n in b.len() - 8..b.len() {
        b[n] ^= 1;
        assert!(decompress(&b, 128, false, true).is_err());
        b[n] ^= 1;
    }
}
