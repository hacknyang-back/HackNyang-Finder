"""자체 창과 새로 만든 두 폴더로 모음 인수 경로를 확인한다."""
from pathlib import Path
import subprocess, tempfile, hashlib, sys, os, time
import gui as g

def snapshot(root):
    return {p.relative_to(root): (p.stat().st_mtime_ns, p.stat().st_file_attributes,
                                  hashlib.sha256(p.read_bytes()).digest())
            for p in root.rglob('*') if p.is_file()}

def launch(exe):
    g.h = 0
    g.proc = subprocess.Popen([str(exe)],cwd=exe.parent)
    g.h = g.wait(g.window)
    g.wait(lambda:g.ctl(63))
    g.u.MoveWindow(g.h,0,0,1330,750,True)

def close():
    if g.h:
        g.u.PostMessageW(g.h,16,0,0)
    assert g.proc.wait(5)==0

def expect(text,n):
    g.wait(lambda:text in g.get(7) and g.count()==n)
    print(g.get(7),flush=True)

def select():
    g.u.SendMessageW(g.ctl(5),256,36,0)
    g.u.SendMessageW(g.ctl(5),257,36,0)
    g.wait(lambda:g.u.SendMessageW(g.ctl(5),4146,0,0)==1)

def run(exe):
    root=Path(tempfile.mkdtemp(dir='lab')).resolve()
    a,b=root/'수업',root/'여행'
    a.mkdir()
    b.mkdir()
    (a/'도커.md').write_text('docker run -p 8081:80',encoding='utf8')
    (b/'IMG.jpg').write_bytes(b'fixture')
    before=snapshot(root)
    os.environ['FINDER_EVIDENCE_ROOT']='lab/results/08'
    launch(exe)
    try:
        for n,d in enumerate([a,b],1):
            g.put(2,d)
            g.click(4)
            expect('완료',n)
        g.click(63)
        g.wait(lambda:g.u.IsWindowVisible(g.ctl(64)))
        g.put(1,'ㄷㅋ')
        expect('결과 1개',1)
        for name in ['도커 교재','월요일 수업']:
            g.put(64,name)
            g.click(66)
            g.wait(lambda:not g.get(64))
            select()
            g.click(69)
            expect(name,1)
        g.click(72)
        g.wait(lambda:'대표' in g.get(9))
        g.snap('lesson')
        g.click(70)
        expect('월요일 수업',0)
        g.click(76)
        expect('월요일 수업',1)
        g.click(77)
        expect('월요일 수업',0)
        g.u.SendMessageW(g.ctl(65),334,0,0)
        g.click(68)
        expect('도커 교재',1)
        g.put(1,'')
        g.click(83)
        expect('모아 보기',2)
        select()
        g.put(64,'수업용')
        g.u.SendMessageW(g.h,273,127,0)
        g.wait(lambda:'#수업용' in g.get(9))
        g.put(1,'태그:수업용')
        expect('결과 1개',1)
        g.put(64,'준비물')
        g.click(67)
        expect('준비물',1)
        g.click(83)
        expect('모아 보기',2)
        g.click(82)
        expect('결과 0개',0)
        assert before==snapshot(root)
        (b/'새 자료.zip').write_bytes(b'new')
        before=snapshot(root)
        g.wait(lambda:'3개 발견' in g.get(7) and '완료' in g.get(7))
        g.click(79)
        expect('결과 1개',1)
        g.snap('changes')
        assert before==snapshot(root)
    finally:
        close()
    launch(exe)
    try:
        assert g.u.SendMessageW(g.ctl(65),326,0,0)==0
        assert g.count()==0 and before==snapshot(root)
        print('다시 실행 · 자동 저장 0 · 원본 변동 0')
    finally:
        close()

if __name__=='__main__':
    run(Path(sys.argv[1]).resolve())
