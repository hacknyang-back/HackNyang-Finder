"""대상 PID만 측정한다. 전용 상주량은 공유 불가능한 실제 페이지 합계다."""
import ctypes as C,ctypes.wintypes as W,os,time,subprocess,sys,json
k=C.windll.kernel32
ps=C.windll.psapi
D=W.DWORD
N=C.c_size_t
def sample(pid):
    h=W.HANDLE(k.OpenProcess(0x410,False,pid))
    assert h.value
    data=(N*10)()
    assert ps.GetProcessMemoryInfo(h,C.byref(data),C.sizeof(data))
    result=dict(working=data[2],private=data[9])
    count=D()
    assert k.GetProcessHandleCount(h,C.byref(count))
    result['handles']=count.value
    times=[C.c_longlong() for _ in range(4)]
    assert k.GetProcessTimes(h,*[C.byref(t) for t in times])
    result['cpu_ms']=(times[2].value+times[3].value)/10000
    io=(C.c_ulonglong*6)()
    assert k.GetProcessIoCounters(h,C.byref(io))
    result.update(read=io[3],write=io[4],other=io[5])
    pages=(N*(data[2]//4096+8192))()
    if ps.QueryWorkingSet(h,pages,C.sizeof(pages)):
        result['private_ws']=sum(1 for v in pages[1:pages[0]+1] if not v&256)*4096
    k.CloseHandle(h)
    snap=W.HANDLE(k.CreateToolhelp32Snapshot(6,0))
    entry=(D*7)(28)
    threads=children=0
    ok=k.Thread32First(snap,entry)
    while ok:
        threads+=int(entry[3]==pid)
        ok=k.Thread32Next(snap,entry)
    class PE(C.Structure):
        _fields_=[('size',D),('use',D),('pid',D),('heap',N),('mod',D),('threads',D),('parent',D),('base',D),('flags',D),('name',W.WCHAR*260)]
    e=PE();e.size=C.sizeof(e)
    ok=k.Process32FirstW(snap,C.byref(e))
    while ok:
        children+=int(e.parent==pid)
        ok=k.Process32NextW(snap,C.byref(e))
    k.CloseHandle(snap)
    result.update(threads=threads,children=children)
    return result
if __name__=='__main__':
    with subprocess.Popen([sys.argv[1],'--ignored','--exact','check::bench','--nocapture'],stdout=subprocess.PIPE,text=True,encoding='utf8') as p:
        for line in p.stdout:
            print(line.strip())
            if line.startswith('INDEXED'):print('메모리 색인 직후',sample(p.pid))
        assert p.wait()==0
