"""시험용 가짜 PC를 lab 아래에 만든다. 모든 파일은 여기서 새로 만든다."""
import os, sys, time, zipfile
from pathlib import Path
from xml.sax.saxutils import escape as x

def pack(path, files):
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        for n, s in files.items(): z.writestr(n, s)

A = 'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
def rels(items):
    return '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join(
        f'<Relationship Id="{i}" Type="{REL}/{t}" Target="{g}"/>' for i, t, g in items) + '</Relationships>'
def shapes(lines):
    return '<p:cSld><p:spTree>' + ''.join(f'<p:sp><p:txBody><a:p><a:r><a:t>{x(s)}</a:t></a:r></a:p></p:txBody></p:sp>' for s in lines) + '</p:spTree></p:cSld>'
def pptx(path, slides, notes={}):
    """slides: 슬라이드마다 글 줄 목록. notes: 번호(1부터)별 발표자 노트."""
    ct = '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/></Types>'
    f = {'[Content_Types].xml': ct, '_rels/.rels': rels([('r1', 'officeDocument', 'ppt/presentation.xml')]),
         'ppt/presentation.xml': f'<p:presentation {A}><p:sldIdLst>' + ''.join(f'<p:sldId id="{255+i}" r:id="s{i}"/>' for i in range(1, len(slides)+1)) + '</p:sldIdLst></p:presentation>',
         'ppt/_rels/presentation.xml.rels': rels([(f's{i}', 'slide', f'slides/slide{i}.xml') for i in range(1, len(slides)+1)])}
    for i, lines in enumerate(slides, 1):
        f[f'ppt/slides/slide{i}.xml'] = f'<p:sld {A}>{shapes(lines)}</p:sld>'
        if i in notes:
            f[f'ppt/slides/_rels/slide{i}.xml.rels'] = rels([('n', 'notesSlide', f'../notesSlides/notesSlide{i}.xml')])
            f[f'ppt/notesSlides/notesSlide{i}.xml'] = f'<p:notes {A}>{shapes([notes[i]])}</p:notes>'
    pack(path, f)
def docx(path, lines):
    w = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
    pack(path, {'[Content_Types].xml': '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>',
        '_rels/.rels': rels([('r1', 'officeDocument', 'word/document.xml')]),
        'word/document.xml': f'<w:document {w}><w:body>' + ''.join(f'<w:p><w:r><w:t>{x(s)}</w:t></w:r></w:p>' for s in lines) + '</w:body></w:document>'})
def xlsx(path, sheets):
    """sheets: {시트 이름: 줄 목록}"""
    m = f'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{REL}"'
    f = {'[Content_Types].xml': '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>',
         '_rels/.rels': rels([('r1', 'officeDocument', 'xl/workbook.xml')]),
         'xl/workbook.xml': f'<workbook {m}><sheets>' + ''.join(f'<sheet name="{x(n)}" sheetId="{i}" r:id="s{i}"/>' for i, n in enumerate(sheets, 1)) + '</sheets></workbook>',
         'xl/_rels/workbook.xml.rels': rels([(f's{i}', 'worksheet', f'worksheets/sheet{i}.xml') for i in range(1, len(sheets)+1)])}
    for i, rows in enumerate(sheets.values(), 1):
        f[f'xl/worksheets/sheet{i}.xml'] = f'<worksheet {m}><sheetData>' + ''.join(
            f'<row r="{r}">' + ''.join(f'<c r="{chr(65+c)}{r}" t="inlineStr"><is><t>{x(str(v))}</t></is></c>' for c, v in enumerate(row)) + '</row>' for r, row in enumerate(rows, 1)) + '</sheetData></worksheet>'
    pack(path, f)
def hwpx(path, lines):
    h = 'xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph"'
    pack(path, {'mimetype': 'application/hwp+zip',
        'version.xml': '<hv:HCFVersion xmlns:hv="http://www.hancom.co.kr/hwpml/2011/version" tagetApplication="WORDPROCESSOR" major="5" minor="0"/>',
        'META-INF/container.xml': '<ocf:container xmlns:ocf="urn:oasis:names:tc:opendocument:xmlns:container"><ocf:rootfiles><ocf:rootfile full-path="Contents/content.hpf" media-type="application/hwpml-package+xml"/></ocf:rootfiles></ocf:container>',
        'Contents/content.hpf': '<opf:package xmlns:opf="http://www.idpf.org/2007/opf/"><opf:manifest><opf:item id="section0" href="Contents/section0.xml" media-type="application/xml"/></opf:manifest><opf:spine><opf:itemref idref="section0"/></opf:spine></opf:package>',
        'Contents/section0.xml': f'<hs:sec {h}>' + ''.join(f'<hp:p><hp:run><hp:t>{x(s)}</hp:t></hp:run></hp:p>' for s in lines) + '</hs:sec>'})
def picture(path, n=0, w=640, h=400):
    """작은 구조 그림. 상자 몇 개와 줄로 이루어진다."""
    import struct, zlib
    px = [[(250, 248, 246)]*w for _ in range(h)]
    def box(x0, y0, x1, y1, c):
        for yy in range(y0, y1): px[yy][x0:x1] = [c]*(x1-x0)
    for i in range(3 + n):
        box(90, 60+i*52, 550, 60+i*52+42, [(63, 127, 191), (122, 80, 66), (95, 154, 44), (207, 122, 31), (185, 138, 58)][i % 5])
        box(110, 76+i*52, 260+i*30, 84+i*52, (255, 255, 255))
    raw = b''.join(b'\0' + bytes(v for p in r for v in p) for r in px)
    chunk = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t+d))
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))
def age(path, days, hour=14):
    t = time.time() - days * 86400
    l = time.localtime(t)
    t = time.mktime((l.tm_year, l.tm_mon, l.tm_mday, min(hour, 23), 10, 0, 0, 0, -1))
    os.utime(path, (min(t, time.time()-60),)*2)

def desk(root):
    """화면과 다섯 장면에 쓰는 작은 가짜 PC."""
    root = Path(root)
    d, t, w, p = (root/n for n in ('문서', '바탕화면', '다운로드', '사진'))
    for n in (d, t, w, p, root/'드라이브'): n.mkdir(parents=True, exist_ok=True)
    made = []
    def put(path, days, fn, *a, **k):
        fn(path, *a, **k); made.append((path, days))
    text = lambda path, s: (path.parent.mkdir(parents=True, exist_ok=True), path.write_text(s, encoding='utf8'))
    put(d/'수업/1월/도커 수업 3일차.pptx', 1, pptx, [
        ['도커 수업 3일차', '이미지와 컨테이너'],
        ['이미지는 층으로 쌓인다', '도커를 쓰면 같은 환경을 어디서나 만들 수 있다', '바뀐 층만 다시 받는다'],
        ['실습: 내 이미지 만들기', 'Dockerfile을 쓰고 build로 만든다'],
        ['정리와 다음 시간 안내']], notes={3: '모두 끝날 때까지 기다리고 포트 번호를 다시 확인한다'})
    put(d/'수업/1월/도커 수업 2일차.pptx', 8, pptx, [['도커 수업 2일차'], ['컨테이너를 켜고 끄기', '포트 연결']])
    put(t/'도커 수업 계획.hwpx', 3, hwpx, ['도커 수업 계획', '1일차 설치와 첫 컨테이너', '2일차 켜고 끄기', '3일차 이미지 만들기', '준비물: 노트북, 충전기'])
    put(w/'실습 안내.docx', 5, docx, ['실습 안내', '먼저 도커를 설치하고 버전을 확인합니다.', '설치가 끝나면 첫 컨테이너를 켜 봅니다.', '안 되면 손을 들어 주세요.'])
    put(d/'수업/출석부.xlsx', 2, xlsx, {'1월': [['이름', '1일차', '2일차'], ['김하늘', '출석', '출석'], ['이바다', '출석', '지각']], '도커 점수': [['이름', '점수'], ['김하늘', 92]]})
    put(d/'수업/네트워크 기초.pptx', 20, pptx, [['네트워크 기초'], ['주소와 포트', '서브넷은 동네를 나누는 일과 같다']])
    put(w/'과제(3).hwpx', 4, hwpx, ['과제 3', '컨테이너 세 개를 이어 보고 그림으로 그려 오기'])
    put(w/'과제(2).hwpx', 6, hwpx, ['과제 2', '서브넷 계산하기'])
    put(d/'회의록 12월.docx', 12, docx, ['12월 회의록', '새 학기 강의실과 장비를 정했다', '다음 회의는 1월 둘째 주'])
    put(d/'장보기.txt', 0, text, '우유\n달걀\n귤 한 상자\n')
    put(d/'keyboard 단축키 모음.txt', 15, text, '복사 Ctrl+C\n붙여넣기 Ctrl+V\n')
    put(t/'할 일.txt', 0, text, '강의실 열쇠 받기\n도커 실습 파일 올리기\n')
    put(w/'setup-tool.exe', 40, text, 'not a real program')
    put(w/'영수증.pdf.exe', 2, text, 'not a real program')
    put(w/'수업 자료 모음.zip', 9, lambda q: pack(q, {'a.txt': 'x'*2000}))
    put(d/'수업/수업 영상.mp4', 30, lambda q: q.write_bytes(b'\0'*4_500_000))
    put(d/'수업/쉬는 시간 음악.mp3', 33, lambda q: q.write_bytes(b'\0'*900_000))
    (d/'수업/도커 그림 자료').mkdir(exist_ok=True)
    for n in range(3): put(d/f'수업/도커 그림 자료/구조 {n+1}.png', 7+n, picture, n)
    put(d/('아주 긴 한글 이름을 가진 수업 준비 자료 정리본과 지난 학기 학생 의견 모음 그리고 다음 학기 계획 최종 수정본 진짜 마지막 (2).docx'), 11, docx, ['긴 이름 문서', '도커 이야기도 조금 있다'])
    put(t/'보고서\u202efdp.exe', 13, text, 'not a real program')
    for q, n in made: age(q, n)
    return root

if __name__ == '__main__':
    desk(sys.argv[1])
