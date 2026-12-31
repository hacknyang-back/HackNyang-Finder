"""실제 1만 개의 짧은 파일로 GUI 질의와 재검사를 분리해 잰다."""
import gui as g
from pathlib import Path
import tempfile,subprocess,time,sys,shutil,os
from statistics import median
def make():
    assert shutil.disk_usage('lab').free>512*1024**2
    root=Path(tempfile.mkdtemp(dir='lab')).resolve()
    for n in range(10000):
        d=root/f'{n//100:02}'
        if n%100==0:d.mkdir()
        label='도커' if n%10==0 else '자료'
        with (d/f'{label} {n:04}.txt').open('xb') as f:f.write(b'0123456789abcdef')
    return root
def run(binary,root):
    g.h=0
    g.proc=subprocess.Popen([binary],cwd=binary.parent)
    try:
        g.h=g.wait(g.window)
        g.put(2,root);g.put(1,'ㄷㅋ')
        start=time.perf_counter();g.click(4)
        g.wait(lambda:g.count()>0,90);first=time.perf_counter()
        g.wait(lambda:'완료' in g.get(7) and '10000개 발견' in g.get(7) and g.count()==1000,90)
        print('실제 10000개, 내용 합계 160000 B, 1000개 일치. 첫 행 / 첫 검사 완료 ms',round((first-start)*1000,3),round((time.perf_counter()-start)*1000,3))
        g.u.SendMessageW(g.ctl(1),0x10D,0,0)
        for q,expected in [('ㄷ',1000),('도',1000),('돜',0),('도커',1000)]:
            g.put(1,q)
            g.wait(lambda:f'결과 {expected}개' in g.get(7) and g.count()==expected and g.get(1)==q)
            time.sleep(.12)
            assert g.count()==expected
        g.u.SendMessageW(g.ctl(1),0x10E,0,0)
        print('조합 문자열 모의 입력 4단계 통과. 실제 창 DPI',g.u.GetDpiForWindow(g.h))
        times=[]
        for _ in range(5):
            g.put(1,'자료');g.wait(lambda:g.count()==9000)
            start=time.perf_counter();g.put(1,'ㄷㅋ');g.wait(lambda:g.count()==1000 and '완료' in g.get(7))
            times.append(round((time.perf_counter()-start)*1000,3))
        print('같은 색인 재검색 ms',times,'중앙값',median(times))
        start=time.perf_counter();g.click(15)
        g.wait(lambda:g.count()==0 or '완료' not in g.get(7))
        g.wait(lambda:g.count()==1000 and '완료' in g.get(7) and '10000개 발견' in g.get(7),90)
        print('디스크 재열거 ms',round((time.perf_counter()-start)*1000,3))
    finally:
        if g.h:g.u.PostMessageW(g.h,16,0,0)
        try:assert g.proc.wait(6)==0
        except subprocess.TimeoutExpired:g.proc.terminate();raise
if __name__=='__main__':
    saved=Path('lab/real-case.txt')
    if saved.is_file():
        import re
        name=saved.read_text().strip()
        assert re.fullmatch('tmp[a-z0-9_]+',name)
        root=Path('lab',name).absolute()
        assert not root.is_junction() and not root.is_symlink()
        assert len(list(root.glob('*/*.txt')))==10000
    else:
        root=make()
        saved.write_text(root.name)
    for path in sys.argv[1:]:
        print(os.environ.get("FINDER_STAGE",Path(path).parent.name))
        run(Path(path).resolve(),root)

