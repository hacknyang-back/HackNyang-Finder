"""전용 작업본 두 개에서 각각 검증한 시험용 실행 파일을 교대 측정한다."""
import hashlib, re, subprocess, sys, time
from pathlib import Path
from measure08 import start, close, command, stats, g, resources, snapshot

def index(*versions):
    samples = [[] for _ in versions]
    for i in range(5):
        for j in range(len(versions)):
            version=(i+j)%len(versions)
            p = subprocess.run([sys.executable, 'tools/metrics.py', versions[version]],
                               capture_output=True, check=True, encoding='utf8')
            print(('07','08','서랍','완성')[version], i+1, p.stdout, flush=True)
            elapsed = re.search(r'all 96 p50=(\d+) ', p.stdout)
            assert elapsed and '1 passed' in p.stdout
            samples[version].append(int(elapsed.group(1))/1000)
    for version,x in zip(('07','08','서랍','완성'), samples):
        stats(version+' 10만 건 96회 전체 중앙값 ms',x)

def background(exe):
    root=Path(Path('lab/corpus').read_text().strip())
    assert root.parent==Path('lab').resolve() and root.name.startswith('scenes-')
    before=snapshot(root)
    data=b'example '*131072
    def task():
        t=time.monotonic()
        for _ in range(320):
            hashlib.sha256(data).digest()
        return round(1000*(time.monotonic()-t),3)
    task()
    empty=[]; quiet=[]; duration=[[],[]]
    for mode in [0,1]:
        start(exe)
        try:
            g.put(2,root)
            g.click(4)
            g.wait(lambda:'완료' in g.get(7) and g.count()==1123)
            g.put(1,'small')
            g.wait(lambda:g.count()==100 and '완료' in g.get(7))
            if mode:
                g.click(18)
                g.wait(lambda:'✓' in g.get(18))
            for n in range(5):
                if mode and n%2==0:
                    empty.append(task())
                t=time.monotonic()
                command(95)
                g.wait(lambda:'분석 중' in g.get(7))
                if mode:
                    quiet.append(task())
                    assert '분석 중' in g.get(7)
                g.wait(lambda:'축소 해독 100/100' in g.get(7),90)
                duration[mode].append(round(time.monotonic()-t,3))
                print('저부하',mode,n,duration[mode][-1],resources(),flush=True)
                command(89)
                g.wait(lambda:g.count()==100 and '완료' in g.get(7))
                if mode and n%2:
                    empty.append(task())
        finally:
            close()
    for name,values in zip(['보조 작업 단독 ms','조용히 검사 중 보조 작업 ms','기본 100장 초','조용히 100장 초'],[empty,quiet,*duration]):
        stats(name,values)
        print(values)
    assert snapshot(root)==before

if __name__=='__main__':
    if sys.argv[1]=='index':
        index(*sys.argv[2:])
    else:
        background(Path('target/release/HackNyangFinder.exe').resolve())
