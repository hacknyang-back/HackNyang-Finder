"""제한을 추가하지 않은 시험용 Job으로 자기 창과 그 자식의 실행 비용만 합산한다."""
import ctypes as C, tempfile, sys, time
from pathlib import Path
from measure08 import g, start, close, snapshot, resources, command, stats

k=C.windll.kernel32
k.CreateJobObjectW.restype=C.c_void_p
def accounting(job):
    # x64 JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION, EXTENDED_LIMIT_INFORMATION
    values=(C.c_ulonglong*12)()
    limits=(C.c_ulonglong*18)()
    assert k.QueryInformationJobObject(job,8,C.byref(values),C.sizeof(values),None)
    assert k.QueryInformationJobObject(job,9,C.byref(limits),C.sizeof(limits),None)
    return dict(cpu_ms=(values[0]+values[1])/10000,total=values[4]>>32,
                active=values[5]&0xffffffff,read=values[9],write=values[10],
                peak_commit=limits[17])

def cost(exe,folder,mode):
    job=C.c_void_p(k.CreateJobObjectW(None,None))
    assert job.value and C.sizeof(C.c_void_p)==8
    start(exe)
    try:
        assert k.AssignProcessToJobObject(job,C.c_void_p(int(g.proc._handle)))
        g.put(2,folder)
        g.click(4)
        g.wait(lambda:'완료' in g.get(7) and g.count()==(2 if mode==60 else 1123))
        if mode!=60:
            q,n=('small',100) if mode==95 else ('ext:txt,md',120)
            g.put(1,q)
            g.wait(lambda:g.count()==n and '완료' in g.get(7))
        base=accounting(job)
        parent=resources()
        assert base['active']==1
        t=time.monotonic()
        command(mode)
        label={60:'후보 제외',95:'축소 해독 100/100',96:'본문 색인 120/120'}[mode]
        g.wait(lambda:label in g.get(7),90)
        elapsed=round(1000*(time.monotonic()-t),2)
        end=accounting(job)
        after=resources()
        assert end['total']>1 and end['active']==1 and after['children']==0
        print(mode,elapsed,'ms',end,'본체 CPU 증가 ms',after['cpu_ms']-parent['cpu_ms'],
              '합계 증가', {n:end[n]-base[n] for n in ['cpu_ms','read','write']},flush=True)
        return elapsed,end['cpu_ms']-base['cpu_ms'],end['peak_commit']
    finally:
        close()
        k.CloseHandle(job)

if __name__=='__main__':
    old=Path(sys.argv[1]).resolve()
    exe=Path('target/release/HackNyangFinder.exe').resolve()
    corpus=Path(Path('lab/corpus').read_text().strip())
    assert corpus.parent==Path('lab').resolve() and corpus.name.startswith('scenes-')
    root=Path(tempfile.mkdtemp(dir='lab')).resolve()
    for name in ['1-a.jpg','1-q.jpg']:
        (root/name).write_bytes((corpus/name).read_bytes())
    before=snapshot(root),snapshot(corpus)
    readings={old:[],exe:[]}
    for i in range(5):
        for app in ([old,exe] if not i%2 else [exe,old]):
            readings[app].append(cost(app,root,60))
    for app,label in [(old,'07'),(exe,'08')]:
        for name,x in zip(['그림 비교 ms','합계 CPU ms','최고 커밋 B'],zip(*readings[app])):
            stats(label+' '+name,x)
    for mode in [95,96]:
        cost(exe,corpus,mode)
    assert before==(snapshot(root),snapshot(corpus))
    print('시험 원본 변동 0')
