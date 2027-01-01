"""직접 시작한 시험 창에서 분석 시 추가된 스레드의 종료와 자식 종료를 따로 관측한다."""
import ctypes as C
from ctypes import wintypes as W
import time
from pathlib import Path
from measure08 import g, start, close, resources, command, snapshot

def threads():
    k=C.windll.kernel32
    k.CreateToolhelp32Snapshot.restype=W.HANDLE
    snap=k.CreateToolhelp32Snapshot(4,0)
    entry=(W.DWORD*7)(28)
    try:
        items=set()
        ok=k.Thread32First(snap,C.byref(entry))
        while ok:
            if entry[3]==g.proc.pid:
                items.add(entry[2])
            ok=k.Thread32Next(snap,C.byref(entry))
        assert items
        return items
    finally:
        k.CloseHandle(W.HANDLE(snap))

def main():
    corpus=Path(Path('lab/corpus').read_text().strip())
    assert corpus.name.startswith('scenes-') and corpus.parent==Path('lab').resolve()
    before=snapshot(corpus)
    start(Path('target/release/HackNyangFinder.exe').resolve())
    try:
        g.put(2,corpus)
        command(4)
        g.wait(lambda:'완료' in g.get(7) and g.count()==1123)
        for m in [95,96,95,96,95]:
            time.sleep(.25)
            base=threads()
            command(m)
            g.wait(lambda:'분석 중' in g.get(7))
            g.wait(lambda:resources()['children']>0)
            extra=threads()-base
            assert extra
            t=time.monotonic()
            command(17)
            g.wait(lambda:'분석을 취소' in g.get(7))
            shown=1000*(time.monotonic()-t)
            g.wait(lambda:not threads().intersection(extra),5)
            stopped=1000*(time.monotonic()-t)
            g.wait(lambda:resources()['children']==0,5)
            print(m,'새 스레드',len(extra),'표시·종료·자식 0 관측 ms',
                  round(shown,3),round(stopped,3),round(1000*(time.monotonic()-t),3),flush=True)
            assert shown<=250 and stopped<=2000
    finally:
        close()
        assert snapshot(corpus)==before

if __name__=='__main__':
    main()
