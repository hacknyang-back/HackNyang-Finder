"""작은 문서와 실패 표본을 직접 만든다. 사용자 문서는 인자로 받지 않는다."""
import io,zipfile,struct,zlib,tempfile,sys,subprocess,hashlib,time
from pathlib import Path
import gui as g

def archive(parts):
    mem=io.BytesIO()
    with zipfile.ZipFile(mem,'w') as z:
        for k,v in parts.items():
            z.writestr(zipfile.ZipInfo(k,date_time=(2026,1,1,0,0,0)),v,compress_type=0 if k=='mimetype' else 8)
    return mem.getvalue()
def pixel(r):
    def chunk(t,v):return struct.pack('>I',len(v))+t+v+struct.pack('>I',zlib.crc32(t+v))
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',1,1,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(bytes([0,r,30,45])))+chunk(b'IEND',b'')
def hwpx(n=80,r=10,phrase='도커 네트워크',order=('s1','s0')):
    def p(t):return '<hp:p paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>'+t+'</hp:t></hp:run></hp:p>'
    def section(t):return '<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core">'+t+'</hs:sec>'
    hpf='<opf:package xmlns:opf="http://www.idpf.org/2007/opf"><opf:manifest>'+''.join(f'<opf:item id="s{i}" href="Contents/section{i}.xml" media-type="application/xml"/>' for i in (0,1))+'<opf:item id="pic" href="BinData/pic.png" media-type="image/png"/></opf:manifest><opf:spine>'+''.join(f'<opf:itemref idref="{i}"/>' for i in order)+'</opf:spine></opf:package>'
    table='<hp:p><hp:run><hp:tbl rowCnt="1" colCnt="2"><hp:tr>'+''.join('<hp:tc><hp:subList>'+p(v)+'</hp:subList></hp:tc>' for v in ['포트',str(n)])+'</hp:tr></hp:tbl></hp:run></hp:p>'
    return {'mimetype':'application/hwp+zip',
        'version.xml':'<hv:HCFVersion xmlns:hv="http://www.hancom.co.kr/hwpml/2011/version" major="5" minor="1"/>',
        'META-INF/container.xml':'<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="Contents/content.hpf" media-type="application/hwpml-package+xml"/></rootfiles></container>',
        'Contents/content.hpf':hpf,
        'Contents/header.xml':'<hh:head xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" secCnt="2"/>',
        'Contents/section0.xml':section(table+'<hp:p><hp:run><hp:pic><hc:img binaryItemIDRef="pic"/></hp:pic></hp:run></hp:p>'),
        'Contents/section1.xml':section(p('컨테이너를 준비합니다.')+p(phrase+' 설정을 확인합니다.')+p('포트 번호를 적으세요.')),
        'BinData/pic.png':pixel(r)}
def docx():
    return {'[Content_Types].xml':'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>',
       '_rels/.rels':'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>',
       'word/document.xml':'<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>개요입니다. 도커 </w:t></w:r><w:r><w:t>네트워크 설정. 확인합니다.</w:t></w:r></w:p></w:body></w:document>'}
def pdf():
    text='도커 네트워크'
    def stream(b):
        b=zlib.compress(b)
        return b'<< /Length %d /Filter /FlateDecode >>\nstream\n'%len(b)+b+b'\nendstream'
    cmap=('/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Finder def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n%d beginbfchar\n'%len(text)+''.join(f'<{i:04X}> <{ord(c):04X}>\n' for i,c in enumerate(text,1))+'endbfchar\nendcmap\nCMapName currentdict /CMap defineresource pop\nend end').encode()
    body=('BT /F1 12 Tf 50 700 Td <'+''.join(f'{i:04X}' for i in range(1,len(text)+1))+'> Tj ET').encode()
    objects=[b'<< /Type /Catalog /Pages 2 0 R >>',b'<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
        b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>',
        b'<< /Type /Font /Subtype /Type0 /BaseFont /Finder /Encoding /Identity-H /ToUnicode 6 0 R /DescendantFonts [7 0 R] >>',
        stream(body),stream(cmap),b'<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Finder /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> >>']
    b=b'%PDF-1.6\n';loc=[]
    for i,obj in enumerate(objects,1):loc.append(len(b));b+=b'%d 0 obj\n'%i+obj+b'\nendobj\n'
    off=len(b)
    return b+b'xref\n0 8\n0000000000 65535 f \n'+b''.join(b'%010d 00000 n \n'%x for x in loc)+b'trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n'%off

def fixtures():
    files={'교재.hwpx':archive(hwpx()),'교재 수정.hwpx':archive(hwpx(r=200)),
           '실습.docx':archive(docx()),'요약.pdf':pdf(),'다른 자료.hwpx':archive(hwpx(phrase='저장 장치')),
           '손상.hwpx':b'PK\x03\x04','숫자.hwpx':archive(hwpx(n=81))}
    return files
def run(exe):
    root=Path(tempfile.mkdtemp(dir='lab')).resolve()
    files=fixtures()
    if len(sys.argv)==3:
        import re
        assert re.fullmatch('case-[0-9]+-[0-9]+',sys.argv[2])
        files['한글.hwp']=(Path('lab')/sys.argv[2]/'sample.hwp').read_bytes()
    for k,b in files.items():(root/k).write_bytes(b)
    g.h=0;g.proc=subprocess.Popen([exe],cwd=exe.parent)
    try:
        g.h=g.wait(g.window);g.u.MoveWindow(g.h,0,0,1240,770,True)
        g.put(2,root);g.click(4);g.wait(lambda:g.count()==len(files) and '완료' in g.get(7))
        g.put(1,'도커 네트워크');g.click(48)
        g.wait(lambda:'미발견' in g.get(7),25)
        print(g.get(7),g.get(9))
        assert f'찾음 {len(files)-2} · 미발견 1 · 읽지 못함 1' in g.get(7)
        assert all(w in g.get(9) for w in ['준비합니다','도커 네트워크','번호를'])
        g.snap('C/doc-search')
        g.click(50);g.wait(lambda:g.count()==2)
        g.snap('C/versions')
        g.click(49);g.wait(lambda:'본문만 일치' in g.get(7),20)
        print(g.get(7),g.get(9))
        assert '그림·첨부 다름' in g.get(9)
        g.snap('C/comparison')
        g.put(1,'');g.click(31);g.wait(lambda:'선택 0개' in g.get(7))
        print(g.get(7))
        for name,b in files.items():assert (root/name).read_bytes()==b
        assert len(list(root.iterdir()))==len(files)
        g.click(19);g.click(10)
        one=Path(tempfile.mkdtemp(dir='lab')).resolve()
        two=Path(tempfile.mkdtemp(dir='lab')).resolve()
        original=files['교재.hwpx']
        (one/'교재.hwpx').write_bytes(original)
        (two/'표 수정.hwpx').write_bytes(archive(hwpx(n=81)))
        g.put(2,one);g.click(4);g.wait(lambda:g.count()==1)
        g.put(2,two);g.click(29);g.wait(lambda:g.count()==2)
        g.click(49);g.wait(lambda:'본문 차이' in g.get(7))
        print(g.get(9));assert '숫자 변경' in g.get(9)
        g.snap('C/numbers')
        g.click(31);g.wait(lambda:'선택 0개' in g.get(7))
        (two/'표 수정.hwpx').write_bytes(archive(hwpx(r=60)))
        g.click(15);time.sleep(.45);g.wait(lambda:'선택 0개' in g.get(7))
        assert g.count()==0
        print('보호본과 그림만 다른 사본 자동 선택 0개')
        (two/'표 수정.hwpx').write_bytes(original)
        assert (two/'표 수정.hwpx').read_bytes()==(one/'교재.hwpx').read_bytes()
        g.click(15);g.wait(lambda:'선택 1개' in g.get(7))
        print('보호본과 완전 일치 사본 1개')
    finally:
        if g.h:g.u.PostMessageW(g.h,16,0,0)
        try:assert g.proc.wait(5)==0
        except subprocess.TimeoutExpired:g.proc.terminate();raise

if __name__=='__main__':
    exe=Path(sys.argv[1]).resolve()
    for k,b in fixtures().items():
        p=subprocess.run([exe,'--read-document',k.split('.')[-1]],input=b,capture_output=True,timeout=7)
        print(k,p.returncode,len(p.stdout),p.stdout[5:].decode(errors='replace')[:100] if p.stdout[:1]==b'\0' else '')
        assert p.stdout[0]==int(not k.startswith('손상'))
    run(exe)

