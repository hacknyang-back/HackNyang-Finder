"""검증본의 자체 창에서 모음 삭제와 조건 변경, 기준본 변경, 쓰기 잠금을 확인한다."""
import ctypes as C, os, subprocess, tempfile, time
from pathlib import Path
from collections08 import select, expect, snapshot, close, launch, g

def accept(cmd,title):
    assert g.u.PostMessageW(g.h,273,cmd,0)
    def popup():
        h=g.u.GetLastActivePopup(g.h)
        if not h or h==g.h:
            return None
        pid=C.c_ulong()
        g.u.GetWindowThreadProcessId(h,C.byref(pid))
        assert pid.value==g.proc.pid and g.u.GetWindow(h,4)==g.h
        name=C.create_unicode_buffer(100)
        g.u.GetWindowTextW(h,name,len(name))
        return h if name.value==title else None
    box=g.wait(popup)
    assert g.u.PostMessageW(box,273,1,0)
    g.wait(lambda:not g.u.IsWindow(box))

def case(exe):
    root=Path(tempfile.mkdtemp(dir='lab')).resolve()
    base=root/'수업.txt'
    base.write_bytes(b'A')
    before=snapshot(root)
    launch(exe)
    try:
        g.put(2,root)
        g.click(4)
        g.wait(lambda:g.count()==1 and '완료' in g.get(7))
        g.click(63)
        for label in ['월요일','화요일']:
            g.put(64,label)
            g.click(66)
            g.wait(lambda:not g.get(64))
            select()
            g.click(69)
            expect(label,1)
        accept(75,'모음만 삭제')
        g.wait(lambda:g.u.SendMessageW(g.ctl(65),326,0,0)==1 and '완료' in g.get(7))
        g.click(68)
        expect('월요일',1)
        select()
        g.click(72)
        g.wait(lambda:'대표' in g.get(9))
        assert before==snapshot(root)
        print('F01 · 모음 하나만 삭제 · 원본 한 개와 첫 소속 유지')
        g.put(1,'ext:txt')
        g.put(64,'문서')
        g.click(67)
        expect('문서',1)
        g.put(1,'ext:pdf')
        expect('문서',0)
        accept(88,'조건 미리보기')
        g.wait(lambda:not g.get(1) and g.count()==0 and '완료' in g.get(7))
        g.click(76)
        expect('문서',1)
        g.click(77)
        expect('문서',0)
        g.click(83)
        expect('모아 보기',1)
        select()
        g.click(69)
        expect('문서',1)
        g.click(71)
        expect('문서',0)
        print('F02 · 조건 변경, 되돌림과 재실행, 포함과 초기화')
        assert before==snapshot(root)
        base.write_bytes(b'Changed fixture only')
        before=snapshot(root)
        g.click(15)
        g.wait(lambda:'완료' in g.get(7) and g.count()==1)
        g.u.SendMessageW(g.ctl(65),334,0,0)
        g.click(68)
        expect('월요일',0)
        g.wait(lambda:'대표가 보이지' in g.get(9))
        print('F21 · 시험 도구가 바꾼 한 건의 대표 승계 0')
        assert g.u.PostMessageW(g.h,256,27,0)
        g.wait(lambda:'취소' in g.get(7))
        assert before==snapshot(root)
    finally:
        close()
    for arg in ('--restore','--delete','--move'):
        g.h=0
        g.proc=subprocess.Popen([str(exe),arg,str(base)],cwd=exe.parent)
        try:
            g.h=g.wait(g.window,12)
            assert g.count()==0
            g.u.SendMessageW(g.h,256,46,0)
            assert g.count()==0
        finally:
            close()
        assert before==snapshot(root)
    print('F36 · 재시작 3회, 인자 3종, 삭제 키 무동작, 경로·원본 변동 0')

if __name__=='__main__':
    os.environ['FINDER_EVIDENCE_ROOT']='lab/results/08'
    case(Path('target/release/HackNyangFinder.exe').resolve())
