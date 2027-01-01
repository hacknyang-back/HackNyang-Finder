"""시작 비용을 프로세스 생성·창 표시·검색칸의 실제 응답으로 분리한다."""
from measure08 import g, close, resources
from pathlib import Path
import subprocess, time, statistics, sys

def measure(exe):
    g.h=0
    a=time.perf_counter()
    g.proc=subprocess.Popen([str(exe)],cwd=exe.parent)
    b=time.perf_counter()
    g.h=g.wait(g.window,15)
    c=time.perf_counter()
    g.wait(lambda:g.ctl(1))
    g.put(1,'검색')
    assert g.get(1)=='검색'
    d=time.perf_counter()
    result=[round(1000*v,2) for v in (b-a,c-b,d-c,d-a)]
    r=resources()
    close()
    return result+[r['user'],r.get('private_ws')]

data={name:[] for name in sys.argv[1:]}
for i in range(7):
    names=list(data)
    for name in names[i%len(names):]+names[:i%len(names)]:
        data[name].append(measure(Path(name).resolve()))
for name,v in data.items():
    print(name,'생성 · 표시 · 응답 · 전체 ms · USER · 전용상주 B',v)
    print('중앙값',[statistics.median(x) for x in zip(*v)])
