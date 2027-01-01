"""기존 08의 실제 고정 모음을 읽어 두 번 제출할 자료를 비교한다."""
import sys, time
from pathlib import Path
from drawer_truth import lesson, revise, verify
from measure08 import g, close, start, command, snapshot, select

def displayed(src,n):
    g.wait(lambda:g.count()==n and '월요일' in g.get(7))
    found=set()
    for i in range(n):
        g.u.SendMessageW(g.ctl(5),256,36 if not i else 40,0)
        def current():
            for line in g.get(9).splitlines():
                if line.startswith(str(src)):
                    path=Path(line).relative_to(src).as_posix()
                    return path if path not in found else None
        found.add(g.wait(current))
    return found

def main():
    src,out,expected=lesson()
    before=snapshot(src)
    start(Path(sys.argv[1]).resolve())
    try:
        g.put(2,src)
        command(4)
        g.wait(lambda:g.count()==15 and '완료' in g.get(7))
        g.click(63)
        g.wait(lambda:g.u.IsWindowVisible(g.ctl(64)))
        g.put(64,'월요일')
        command(66)
        g.wait(lambda:not g.get(64))
        for n in (1,2):
            if n==2:
                assert snapshot(src)==before
                expected=revise(src,expected)
                before=snapshot(src)
                command(15)
                g.wait(lambda:'16개 발견' in g.get(7) and '완료' in g.get(7))
                command(68)
                g.wait(lambda:'월요일' in g.get(7))
                print("이전 지정 유지 수",g.count(),g.get(7))
            t=time.monotonic()
            # 직접 지정했던 교재·그림은 교체된 뒤 다시 선택한다.
            if n==2:
                current=displayed(src,12)
                assert current-set(expected)=={'04/숙제.txt'}
                assert set(expected)-current=={'03/index.html','03/draw/a.png','04/신규.txt'}
                g.put(1,'숙제')
                g.wait(lambda:g.count()==1)
                select()
                command(70)
                g.wait(lambda:g.count()==0 and '월요일' in g.get(7))
            else:
                current=set()
            changes=sorted(set(expected)-current)
            for key in changes:
                g.put(1,'path:'+key.replace('/','\\'))
                command(10)
                g.wait(lambda:g.count()==1 and '결과 1개' in g.get(7) and '월요일' not in g.get(7))
                select()
                g.wait(lambda:str(src/key) in g.get(9))
                command(69)
                g.wait(lambda:g.count()==1 and '월요일' in g.get(7))
            g.put(1,'')
            found=displayed(src,14)
            assert found==set(expected)
            print(n,'판 모음 지정',len(changes),'대조 포함 초',time.monotonic()-t)
            dest=out/str(n)
            for key in found:
                path=dest/'자료01'/key
                path.parent.mkdir(exist_ok=True,parents=True)
                with path.open('xb') as f:
                    f.write((src/key).read_bytes())
            verify(dest,expected)
            assert snapshot(src)==before
    finally:
        close()
if __name__=='__main__':
    main()
