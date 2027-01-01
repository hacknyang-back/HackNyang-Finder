"""직접 만든 다운로드 묶음. 파일 이름과 머리글의 정답을 별개로 검사한다."""
from pathlib import Path
import io, os, tempfile, time, zipfile
from measure08 import start, close, command, g, resources, snapshot

def mixed(exe):
    root=Path(tempfile.mkdtemp(dir='lab')).resolve()
    corpus=Path(Path('lab/corpus').read_text().strip())
    assert corpus.parent==Path('lab').resolve() and corpus.name.startswith('scenes-')
    photo=(corpus/'1-small.jpg').read_bytes()
    buf=io.BytesIO()
    with zipfile.ZipFile(buf,'w') as archive:
        archive.writestr('합성.txt','original')
    for n in range(10000):
        folder=root/str(n//100)
        if n%100==0:
            folder.mkdir()
        suffix,content=[
            ('jpg',photo),('zip',buf.getvalue()),('png',photo),('txt',b'MZtest'),
            ('md',b'# note'),('html',b'<p>lesson</p>'),('txt',b'text'),
            ('csv',b'1,2'),('json',b'[]'),('txt',b'example')
        ][n%10]
        (folder/f'강의 {n}.{suffix}').write_bytes(content)
    before=snapshot(root)
    assert len(before)==10000
    start(exe)
    try:
        g.put(2,root)
        t=time.monotonic()
        g.click(4)
        g.wait(lambda:g.count()>0,90)
        first=time.monotonic()-t
        g.wait(lambda:g.count()==10000 and '완료' in g.get(7),90)
        print('이름 첫 결과·완료 초',first,time.monotonic()-t,resources(),flush=True)
        command(123)
        g.wait(lambda:'꺼져' in g.get(7))
        for cmd in (124,125):
            command(cmd)
            g.wait(lambda:'꺼져' in g.get(7))
        assert resources()['children']==0
        g.click(63)
        t=time.monotonic()
        command(98)
        g.wait(lambda:'다운로드 검토 10000개' in g.get(7),90)
        assert '확장자 충돌 2000 · 미확인 6000 · 실행 0' in g.get(7)
        print(g.get(7),time.monotonic()-t,resources(),flush=True)
        g.snap('downloads')
        command(89)
        g.wait(lambda:'완료' in g.get(7) and g.count()==10000)
        for _ in range(3):
            g.u.SendMessageW(g.h,274,0xf020,0)
            g.wait(lambda:g.u.IsIconic(g.h))
            g.u.SendMessageW(g.h,274,0xf120,0)
            g.wait(lambda:not g.u.IsIconic(g.h))
            assert g.count()==10000
        command(15)
        g.wait(lambda:g.count()==10000 and '완료' in g.get(7),90)
    finally:
        close()
    assert snapshot(root)==before
    print('혼합 10000개 원본 변경 0')

if __name__=='__main__':
    os.environ['FINDER_EVIDENCE_ROOT']='lab/results/08'
    mixed(Path('target/release/HackNyangFinder.exe').resolve())
