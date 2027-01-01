"""배포형 Windows 창에서 합성 수업 자료로 두 판을 만든다."""
from pathlib import Path
import os, time
from measure08 import start, close, g, command, snapshot, select
from drawer_truth import lesson, revise, verify
from audit08 import accept

def status(text, n=None, timeout=12):
    g.wait(lambda: text in g.get(7) and (n is None or g.count()==n),timeout)
    print(g.get(7),g.count(),flush=True)

def confirm(cmd):
    accept(cmd,'작업 서랍 · 확인')

def row(text):
    for i in range(g.count()):
        g.u.SendMessageW(g.ctl(5),256,36 if i==0 else 40,0)
        g.wait(lambda:g.u.SendMessageW(g.ctl(5),4146,0,0)==1)
        time.sleep(.03)
        if text in g.get(9):
            return g.get(9)
    raise AssertionError((text,g.get(9)))

def search(q,n):
    g.put(1,q)
    status('완료',n)

def main():
    src,out,expected=lesson()
    before=snapshot(src)
    os.environ['FINDER_EVIDENCE_ROOT']='lab/results/08'
    start(Path('target/release/HackNyangFinder.exe').resolve())
    try:
        g.put(2,src)
        g.click(4)
        status('완료',15)
        t=time.monotonic()
        command(131)
        status('새 서랍')
        g.put(168,'리눅스 03 · 파일 권한')
        g.click(134)
        status('0개 담음')
        search('해설',1)
        select()
        command(132)
        status('1개 담음')
        command(131)
        status('재확인',1)
        select()
        command(141)
        g.wait(lambda:'강사용' in row('해설'))
        search('-해설 -필요',13)
        command(133)
        status('13개 담음')
        command(133)
        status('기존·중복 13개')
        search('index',1)
        command(131)
        status('14개 담음',14)
        g.put(2,out)
        command(146)
        status('해결할 항목 2 · 제안 1개')
        assert not list(out.iterdir())
        g.snap('drawer-check',False)
        confirm(148)
        status('15개 담음',15)
        row('해설')
        command(140)
        status('제외 1개')
        command(144)
        status('제외 0개')
        command(145)
        status('제외 1개')
        command(146)
        status('해결할 항목 0')
        assert not list(out.iterdir())
        print('1판 준비 초',time.monotonic()-t,flush=True)
        confirm(149)
        status('내용 대조 완료')
        first,=out.iterdir()
        first_hash=verify(first,expected)
        assert before==snapshot(src)
        print('1판 원본 변화 0 · 상대 경로·바이트 14개 확인')
        expected=revise(src,expected)
        before=snapshot(src)
        g.click(15)
        status('완료')
        search('신규',1)
        t=time.monotonic()
        select()
        command(132)
        status('총 16개')
        command(131)
        status('재확인 2개',16)
        command(152)
        status('해결할 항목 2')
        assert '복원 불가' in row('index.html')
        command(131)
        status('재확인 2개',16)
        for text in ['index.html','03\\draw\\a.png']:
            row(text)
            command(142)
            time.sleep(.05)
        status('재확인 0개')
        row('숙제')
        command(140)
        status('제외 2개')
        command(146)
        status('해결할 항목 0')
        assert '내용 변경' in row('index.html')
        assert 'a.png · 내용 변경' in g.get(9)
        g.snap('drawer-change',False)
        print('2판 준비 초',time.monotonic()-t,flush=True)
        confirm(149)
        status('내용 대조 완료')
        second,=[x for x in out.iterdir() if x!=first]
        verify(second,expected)
        assert before==snapshot(src)
        assert all(Path(first / name).exists() for name in first_hash)
        import hashlib
        assert first_hash=={name:hashlib.sha256((first/name).read_bytes()).hexdigest() for name in first_hash}
        print('2판 원본 변화 0 · 1판 훼손 0 · 두 번째 폴더 경로·바이트 일치')
        g.snap('drawer-history',False)
    finally:
        close()

if __name__=='__main__':
    main()
