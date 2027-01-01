"""섞인 촬영일과 기기의 사진 3개를 만들어 같은 행사·분할과 일반 사본을 확인한다."""
import struct, tempfile, time, os
from pathlib import Path
from drawer08 import status, row, confirm, start, close, command, g, snapshot, select

def photo(data, camera, text):
    def entry(number,typ,n,pos):
        return struct.pack('<HHII',number,typ,n,pos)
    exif=(b'II*\0\x08\0\0\0'+struct.pack('<H',3)+entry(272,2,6,50)+
          entry(0x8769,4,1,56)+entry(0x8825,4,1,94)+bytes(4)+camera+
          struct.pack('<H',1)+entry(0x9003,2,20,74)+bytes(4)+text+b'\0'+bytes(6))
    app=b'Exif\0\0'+exif
    return data[:2]+b'\xff\xe1'+struct.pack('>H',len(app)+2)+app+data[2:]

def main():
    base=Path('lab') if Path('lab/corpus').exists() else Path('lab/windows08/lab')
    corpus=Path((base/'corpus').read_text().strip())
    assert corpus.name.startswith('scenes-') and corpus.parent==base.resolve()
    root=Path(tempfile.mkdtemp(dir='lab')).resolve()
    src=root/'사진'
    out=root/'내보내기'
    src.mkdir()
    out.mkdir()
    for i,(name,camera,day) in enumerate([
          ('1-a.jpg',b'Cam-A\0',b'2026:12:31 12:01:01'),
          ('1-q.jpg',b'Cam-A\0',b'2026:12:31 12:01:03'),
          ('1-copy.jpg',b'Cam-B\0',b'2027:01:01 14:00:01')]):
        (src/f'가족{i}.jpg').write_bytes(photo((corpus/name).read_bytes(),camera,day))
    before=snapshot(src)
    os.environ['FINDER_EVIDENCE_ROOT']='lab/results/08'
    start(Path('target/release/HackNyangFinder.exe').resolve())
    try:
        g.put(2,src)
        g.click(4)
        status('완료',3)
        command(126)
        status('사진 격자')
        select()
        command(132)
        status('1개 담음')
        command(126)
        status('목록으로')
        command(10)
        status('완료',3)
        command(95)
        status('축소 해독 3/3')
        assert '둘 다 보관' in row('3초 이내')
        assert 'GPS 태그 있음' in row('GPS 태그 있음')
        command(156)
        status('사진 달력',3)
        assert '2026-12-31   2장' in g.get(9) and '2027-01-01   1장' in g.get(9)
        row('가족1.jpg')
        command(132)
        g.wait(lambda:'담음' in g.get(7))
        command(156)
        status('사진 달력',3)
        row('Cam-B')
        g.put(168,'20261231')
        command(157)
        g.wait(lambda:'2026-12-31   3장' in g.get(9))
        for text,event in [('가족0.jpg','연말'),('가족1.jpg','연말'),('가족1.jpg','식사')]:
            row(text)
            g.put(168,event)
            command(158)
            g.wait(lambda:not g.get(168))
            assert event in row(text)
        g.snap('family-events',False)
        command(131)
        status('개 담음')
        if g.count()==1:
            g.put(1,'가족0')
            status('완료',1)
            select()
            command(132)
            status('총 2개')
        g.put(2,out)
        command(147)
        status('해결할 항목 0')
        confirm(149)
        status('내용 대조 완료')
        folder,=out.iterdir()
        sent={p.name:p.read_bytes() for p in folder.rglob('*.jpg')}
        assert len(sent)==2 and '가족1.jpg' in sent
        assert all(b'Exif' in data and (src/name).read_bytes()==data for name,data in sent.items())
        print('연사 유지 · 가상 날짜와 행사 분할 · 일반 사본 EXIF 유지',flush=True)
    finally:
        close()
        assert snapshot(src)==before

if __name__=='__main__':
    main()
