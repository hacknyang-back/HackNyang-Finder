"""별도 실행. 합성 원본과 회전본 1,600쌍을 창의 경로와 후보 번호로 전수 대조한다."""
import os, re, time, tempfile, sys
from pathlib import Path
from measure08 import g, start, close, command, resources, snapshot


def names(count):
    view=g.ctl(5)
    previous=''
    for n in range(count*2):
        key=36 if not n else 40
        g.u.SendMessageW(view,256,key,0)
        g.u.SendMessageW(view,257,key,0)
        def read():
            info=g.get(9).splitlines()
            if len(info)<2 or not info[0].startswith(f'후보 {1+n//2} ·'):
                return None
            name=info[1]
            if re.fullmatch(r'\d{5}\.jpg',name) and name!=previous and info[-1].endswith('\\'+name):
                return name
        previous=g.wait(read,10)
        yield int(previous[:5])


def run():
    root=Path(Path('lab/photos32').read_text().strip())
    assert root.parent==Path('lab').resolve() and root.name.startswith('photos32-')
    assert not root.is_symlink() and not root.is_junction()
    size=40 if '--small' in sys.argv else 32000
    if size==40:
        tiny=Path(tempfile.mkdtemp(dir='lab')).resolve()
        for i in range(size):
            name=f'{i:05}.jpg'
            (tiny/name).write_bytes((root/name).read_bytes())
        root=tiny
    before=snapshot(root)
    assert len(before)==size
    truth={(i-1,i) for i in range(19,size,20)}
    os.environ['FINDER_EVIDENCE_ROOT']='lab/results/08'
    start(Path('target/release/HackNyangFinder.exe').resolve())
    try:
        g.put(2,root)
        command(4)
        g.wait(lambda:g.count()==size and '완료' in g.get(7),120)
        command(95)
        t=time.monotonic()
        while '축소 해독' not in g.get(7):
            assert g.proc.poll() is None and time.monotonic()-t<3500
            print('분석',round(time.monotonic()-t),g.get(7),flush=True)
            time.sleep(5)
        print(g.get(7),flush=True)
        assert f'{size}/{size}' in g.get(7) and f'후보 {len(truth)}쌍' in g.get(7)
        captured=0
        for client in (True,False):
            try:
                g.snap(f'pairs-{size}-'+('client' if client else 'window'),client_only=client)
                captured+=1
            except (AssertionError,OSError) as e:
                print('캡처 실패',client,repr(e),flush=True)
        rows=names(len(truth))
        actual=set()
        for i in range(len(truth)):
            pair=tuple(sorted([next(rows),next(rows)]))
            assert pair not in actual,pair
            actual.add(pair)
            if (i+1)%200==0:
                print('행 대조',i+1,'오답',len(actual-truth),flush=True)
        print('TP FP FN',len(actual&truth),len(actual-truth),len(truth-actual),flush=True)
        assert actual==truth
        assert captured>0
        g.wait(lambda:resources()['children']==0)
    finally:
        close()
        assert before==snapshot(root)
        print('사후 원본 변동 0',flush=True)


if __name__=='__main__':
    run()
