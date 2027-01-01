"""자동 모음의 스냅샷, 서랍 재사용, 정렬과 흐린 사진 보존을 확인한다."""
from pathlib import Path
import os, tempfile, struct, zlib, time
from drawer08 import start, close, g, command, status, row, confirm, snapshot

def blur(amount):
    def chunk(t,d):
        return struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    def light(x,y):
        return 220 if (x-31)**2+(y-38)**2<21**2 else 48
    data=bytearray()
    for y in range(64):
        data.append(0)
        for x in range(64):
            total=sum(light(x+i,y+j) for i in range(-amount,amount+1) for j in range(-amount,amount+1))
            data.extend([total//(2*amount+1)**2]*3)
    return (b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',64,64,8,2,0,0,0))+
            chunk(b'IDAT',zlib.compress(data))+chunk(b'IEND',b''))

def main():
    base=Path(tempfile.mkdtemp(dir='lab')).resolve()
    src,out=base/'사진',base/'사본'
    src.mkdir()
    out.mkdir()
    expected={'장면.png':blur(0),'흐린 장면.png':blur(4)}
    for name,data in expected.items():
        (src/name).write_bytes(data)
    (src/'무관.txt').write_bytes(b'not selected')
    before=snapshot(src)
    os.environ['FINDER_EVIDENCE_ROOT']='lab/results/08'
    start(Path('target/release/HackNyangFinder.exe').resolve())
    try:
        g.put(2,src)
        command(4)
        status('완료',3)
        command(63)
        g.wait(lambda:g.u.IsWindowVisible(g.ctl(64)))
        g.put(1,'ext:png')
        status('완료',2)
        g.put(64,'가족')
        command(67)
        status('가족',2)
        command(93)
        time.sleep(.2)
        status('가족',2)
        command(133)
        status('총 2개')
        g.put(1,'ext:txt')
        status('가족',0)
        confirm_rule()
        status('가족',1)
        command(131)
        status('2개 담음',2)
        assert '모음 · 가족' in row('흐린 장면')
        command(137)
        time.sleep(.15)
        row("흐린 장면")
        command(138)
        time.sleep(.15)
        g.put(168,'다른 일정')
        command(134)
        status('다른 일정',0)
        g.u.SendMessageW(g.ctl(164),334,0,0)
        command(164)
        status('첫 서랍',2)
        row('흐린 장면')
        g.put(168,'다른 일정')
        command(165)
        status('다른 일정',1)
        row('흐린 장면')
        command(139)
        status('다른 일정',0)
        command(144)
        status('다른 일정',1)
        g.u.SendMessageW(g.ctl(164),334,0,0)
        command(164)
        status('첫 서랍',2)
        g.put(2,out)
        command(147)
        status('해결할 항목 0')
        confirm(149)
        status('내용 대조 완료')
        folder,=out.iterdir()
        assert {p.name:p.read_bytes() for p in folder.rglob('*') if p.is_file()}==expected
        g.put(168,'다음 가족사진')
        command(153)
        status('다음 가족사진',2)
        print('정렬·자동 조건 변경 후 고정 2개 · 흐린 사진 포함 · 원본 변화·선택 밖 혼입 0')
        g.u.MoveWindow(g.h,0,0,2260,1730,True)
        command(14)
        g.wait(lambda:g.get(14)=='기본 글씨')
        g.put(168,'한글이 긴 가족사진 작업 서랍 이름과 확인 대상 '+('가족과 친구들 '*4))
        command(135)
        status('한글이 긴',2)
        g.snap('drawer-small',False)
    finally:
        close()
        assert before==snapshot(src)

def confirm_rule():
    from audit08 import accept
    accept(88,'조건 미리보기')

if __name__=='__main__':
    main()
