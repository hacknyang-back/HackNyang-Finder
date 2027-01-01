"""Windows 전용. 자기 창에만 검사 메시지를 보내며 동시에 두 앱을 띄우지 않는다."""
import os, time, statistics, sys, math, ctypes as C, tempfile, subprocess
from pathlib import Path
import gui as g
from metrics import sample
from collections08 import snapshot, select, close
from real_files import make

def command(n):
    g.u.SendMessageW(g.h,273,n,0)

def start(exe):
    g.h=0
    t=time.monotonic()
    g.proc=subprocess.Popen([str(exe)],cwd=exe.parent)
    g.h=g.wait(g.window,15)
    g.wait(lambda:g.ctl(1))
    g.put(1,'검색')
    assert g.get(1)=='검색'
    ms=(time.monotonic()-t)*1000
    g.put(1,'')
    return round(ms,3)

def resources():
    pid=g.proc.pid
    result=sample(pid)
    handle=C.windll.kernel32.OpenProcess(0x410,False,pid)
    assert handle
    result.update(gdi=g.u.GetGuiResources(handle,0),user=g.u.GetGuiResources(handle,1))
    C.windll.kernel32.CloseHandle(handle)
    return result

def stats(label,x):
    print(label,'n',len(x),'first median max',x[0],statistics.median(x),max(x),
          'p95',sorted(x)[math.ceil(len(x)*.95)-1] if len(x)>=200 else '-',flush=True)

def compare(old,new,previous=None,drawer=None):
    versions=[("07",old)]+([("08",previous)] if previous else [])+([("서랍",drawer),("완성",new)] if drawer else [("서랍",new)])
    paths=[x for _,x in versions]
    root=make()
    before=snapshot(root)
    data={exe:([],[]) for exe in paths}
    for i in range(7):
        for exe in paths[i%len(paths):]+paths[:i%len(paths)]:
            first,repeated=data[exe]
            first.append(start(exe))
            try:
                if i>=5:
                    continue
                g.put(2,root)
                g.click(4)
                g.wait(lambda:'완료' in g.get(7) and g.count()==10000,90)
                for _ in range(5):
                    g.put(1,'자료')
                    g.wait(lambda:g.count()==9000)
                    t=time.monotonic()
                    g.put(1,'ㄷㅋ')
                    g.wait(lambda:g.count()==1000 and '완료' in g.get(7))
                    repeated.append(round(1000*(time.monotonic()-t),3))
            finally:
                close()
    for version,exe in versions:
        for label,x in zip(['첫 입력','재검색'],data[exe]):
            stats(version+' '+label,x)
            print(x)
    assert before==snapshot(root)
    print('10000개 합성 원본 변경 0')

def lesson(exe):
    root=Path(tempfile.mkdtemp(dir='lab')).resolve()
    (root/'도커.html').write_text("""<img src="한글%20장.png"><img src="빠짐.png">
    <a href="https://invalid.invalid/">외부</a><!--<img src="가짜">-->
    <link href="lesson.css" rel="stylesheet"><img src="../제외.jpg">""",encoding='utf8')
    (root/'한글 장.png').write_bytes(b'only checking existence')
    (root/'lesson.css').write_text('body{}')
    before=snapshot(root)
    start(exe)
    try:
        g.put(2,root)
        g.click(4)
        g.wait(lambda:g.count()==3 and '완료' in g.get(7))
        g.click(63)
        g.put(1,'ext:html')
        g.wait(lambda:g.count()==1)
        select()
        command(97)
        g.wait(lambda:'확인됨' in g.get(7))
        assert all(s in g.get(7) for s in ['확인됨 2','찾지 못함 1','안전상 제외 1','외부 의존 1'])
        print('연결 점검',g.get(7))
        g.snap('links')
    finally:
        close()
    assert before==snapshot(root)

def busy(exe,root):
    assert root.parent==Path('lab').resolve() and root.name.startswith('scenes-')
    before=snapshot(root)
    start(exe)
    try:
        g.put(2,root)
        g.click(4)
        g.wait(lambda:'완료' in g.get(7) and g.count()==1123,30)
        g.click(63)
        g.click(84)
        g.wait(lambda:g.count()==1003)
        command(126)
        g.wait(lambda:'사진 격자' in g.get(7))
        g.wait(lambda:resources()['read']>100000,20)
        time.sleep(1)
        g.snap('grid')
        for row in (800,52,200,975,2):
            g.u.SendMessageW(g.ctl(5),4115,row,0)
            time.sleep(.12)
        command(126)
        g.wait(lambda:'목록으로' in g.get(7))
        command(95)
        g.wait(lambda:'분석 중' in g.get(7))
        g.click(16)
        g.wait(lambda:'일시 정지' in g.get(7))
        g.click(16)
        g.wait(lambda:'분석 중' in g.get(7))
        times=[]
        for i in range(240):
            q='-small' if i%2 else 'small'
            t=time.monotonic()
            g.put(1,q)
            assert g.get(1)==q
            g.wait(lambda:g.count()==(903 if i%2 else 100))
            times.append(round((time.monotonic()-t)*1000,3))
            if i in [5,120,239]:
                print('부하',i,resources(),flush=True)
        stats('사진 분석 중 검색 결과 표시',times)
        g.wait(lambda:'분석 중' in g.get(7))
        t=time.monotonic()
        g.click(17)
        g.wait(lambda:'분석을 취소' in g.get(7))
        print('취소 표시 ms',round((time.monotonic()-t)*1000,2))
        g.wait(lambda:resources()['children']==0)
        print('자식 0 확인 ms',round((time.monotonic()-t)*1000,2))
        g.put(1,'large-')
        g.wait(lambda:g.count()==3)
        command(95)
        g.wait(lambda:'축소 해독 3/3' in g.get(7),30)
        g.snap('photos')
        print(g.get(7))
        g.put(1,'분석:사진 촬영일:미상')
        g.wait(lambda:g.count()==3 and '이번 사진 분석 3개' in g.get(7))
        g.put(1,'ext:txt,md')
        g.click(85)
        g.wait(lambda:g.count()==120 and '모아 보기' in g.get(7))
        command(96)
        g.wait(lambda:'본문 색인 120/120' in g.get(7),60)
        g.put(1,'제목:Linux 본문:8081')
        g.wait(lambda:g.count()==30 and '이번 본문 색인 120개' in g.get(7))
        print(g.get(7))
        g.snap('filtered')
        g.click(15)
        g.wait(lambda:'이번 본문 색인 0개' in g.get(7) and '완료' in g.get(7) and g.count()==0)
        print('재검사 뒤 본문 색인 폐기')
    finally:
        close()
    assert before==snapshot(root)

def drawer_load():
    command(95)
    g.wait(lambda:'분석 중' in g.get(7))
    times=[];inputs=[]
    for i in range(240):
        s='00000' if i%2 else '00001'
        t=time.monotonic()
        g.put(1,s)
        assert g.get(1)==s
        inputs.append(round(1000*(time.monotonic()-t),3))
        g.wait(lambda:g.count()==1 and not g.u.SendMessageW(g.ctl(5),4146,0,0))
        select()
        g.wait(lambda:s+'.jpg' in g.get(9))
        times.append(round(1000*(time.monotonic()-t),3))
        if i%30==0 or i==1:
            t=time.monotonic()
            command(132)
            g.wait(lambda:'담음' in g.get(7))
            print('서랍 응답 ms',round(1000*(time.monotonic()-t),3),g.get(7),flush=True)
    stats('32천 분석 중 입력',inputs)
    stats('32천 분석 중 검색·선택·상세',times)
    g.wait(lambda:'분석 중' in g.get(7))
    t=time.monotonic()
    command(17)
    g.wait(lambda:'분석을 취소' in g.get(7))
    print('분석 취소 표시 ms',round(1000*(time.monotonic()-t),3),flush=True)
    g.wait(lambda:resources()['children']==0)
    print('자식 0 ms',round(1000*(time.monotonic()-t),3),flush=True)
    command(131)
    g.wait(lambda:g.count()==2 and '2개 담음' in g.get(7))
    g.put(1,'')
    g.wait(lambda:g.count()==32000 and '완료' in g.get(7))
    t=time.monotonic()
    command(133)
    g.wait(lambda:'총 32000개' in g.get(7),30)
    print('32000개 고정 ms',round(1000*(time.monotonic()-t),3),resources(),flush=True)
    command(131)
    g.wait(lambda:g.count()==32000 and '32000개 담음' in g.get(7))
    print('32000개 고정·목록 ms',round(1000*(time.monotonic()-t),3),resources(),flush=True)
    command(162)
    g.wait(lambda:'완료' in g.get(7) and g.count()==32000)
    g.click(63)
    g.wait(lambda:g.u.IsWindowVisible(g.ctl(84)))
    g.click(84)
    g.wait(lambda:'모아 보기' in g.get(7) and g.count()==32000)

def endurance(exe,seconds,large=False):
    capture_error=None
    if large:
        photos=Path(Path('lab/photos32').read_text().strip())
        assert photos.parent==Path('lab').resolve() and photos.name.startswith('photos32-')
        reference=snapshot(photos)
        assert len(reference)==len({x[-1] for x in reference.values()})==32000
        print('JPEG 32000개 해시 모두 서로 다름',sum(p.stat().st_size for p in photos.iterdir()),flush=True)
    root=Path(tempfile.mkdtemp(dir='lab')).resolve()
    for n in (0,1):
        (root/f'교재{n}.txt').write_text(f'실습 808{n}:80',encoding='utf8')
    before=snapshot(root)
    start(exe)
    try:
        t=prev=time.monotonic()
        gap=0
        for i in range(3 if seconds else 0):
            a=resources()
            t0=time.monotonic()
            for _ in range(60):
                time.sleep(1)
                now=time.monotonic()
                gap=max(gap,now-prev)
                prev=now
                assert g.proc.poll() is None
            b=resources()
            elapsed=time.monotonic()-t0
            print('유휴',i+1,elapsed,(b['cpu_ms']-a['cpu_ms'])/elapsed/10/os.cpu_count(),b,flush=True)
        g.put(2,root)
        g.click(4)
        g.wait(lambda:g.count()==2 and '완료' in g.get(7))
        g.click(63)
        for n in range(100 if seconds else 5):
            g.put(1,'ㄱㅈ')
            g.click(85)
            g.wait(lambda:g.count()==2 and '모아 보기' in g.get(7))
            command(49)
            g.wait(lambda:'본문 차이' in g.get(7))
            command(89)
            g.wait(lambda:'모아 보기' in g.get(7))
            g.click(16)
            g.wait(lambda:'일시 정지' in g.get(7))
            command(96)
            g.wait(lambda:'분석 중' in g.get(7))
            g.click(17)
            g.wait(lambda:'취소' in g.get(7))
            g.click(15)
            g.wait(lambda:g.count()==2 and '완료' in g.get(7))
            if n%10==9:
                print('반복',n+1,resources(),flush=True)
            now=time.monotonic()
            gap=max(gap,now-prev)
            prev=now
        if large:
            g.click(19)
            g.wait(lambda:g.count()==0)
            g.put(1,'')
            g.put(2,photos)
            discover=time.monotonic()
            g.click(4)
            g.wait(lambda:g.count()>0,30)
            first=time.monotonic()-discover
            g.wait(lambda:g.count()==32000 and '완료' in g.get(7),90)
            print('JPEG 이름 첫 결과, 완료 초',first,time.monotonic()-discover,resources(),flush=True)
            g.click(84)
            g.wait(lambda:g.count()==32000 and '모아 보기' in g.get(7),30)
            drawer_load()
            print('분석 중 서랍 검증 완료',time.monotonic()-t,flush=True)
            prev=time.monotonic()
            start_scan=time.monotonic()
            command(95)
            g.wait(lambda:'분석 중' in g.get(7))
            while True:
                now=time.monotonic()
                gap=max(gap,now-prev)
                prev=now
                msg=g.get(7)
                assert g.proc.poll() is None
                print('대량',round(now-t,2),round(gap,2),msg,resources(),flush=True)
                if '축소 해독' in msg:
                    print('대량 완료 초',round(now-start_scan,3),msg,flush=True)
                    # 캡처 실패를 그대로 남기되 타이머와 원본 대조까지 중단시키지 않는다.
                    try:
                        g.snap('photos32')
                        print('대량 캡처 성공',flush=True)
                    except (AssertionError,OSError) as exc:
                        capture_error=exc
                        print('대량 캡처 실패',type(exc).__name__,flush=True)
                    break
                if now-t>=seconds-90:
                    g.click(17)
                    g.wait(lambda:'취소' in g.get(7))
                    print('대량 시간 한도 중단',flush=True)
                    break
                time.sleep(5)
            g.click(19)
            g.wait(lambda:g.count()==0)
            g.put(2,root)
            g.click(4)
            g.wait(lambda:g.count()==2 and '완료' in g.get(7))
        while time.monotonic()-t<seconds:
            time.sleep(5)
            now=time.monotonic()
            gap=max(gap,now-prev)
            prev=now
            assert g.proc.poll() is None and g.count()==2
            print('관측',round(now-t,2),'최대 공백',round(gap,2),resources(),flush=True)
        assert gap<15 and resources()['children']==0
    finally:
        close()
    assert before==snapshot(root)
    if large:assert snapshot(photos)==reference
    print('원본 변동 0 · 총 관찰 초',round(time.monotonic()-t,2),flush=True)
    if capture_error is not None:
        raise AssertionError('관측·무결성 대조 완료, 별도 화면 캡처 실패') from capture_error

if __name__=='__main__':
    os.environ['FINDER_EVIDENCE_ROOT']='lab/results/08'
    exe=Path('target/release/HackNyangFinder.exe').resolve()
    if sys.argv[1]=='compare':
        compare(Path(sys.argv[2]).resolve(),exe,Path(sys.argv[3]).resolve() if len(sys.argv)>3 else None,Path(sys.argv[4]).resolve() if len(sys.argv)>4 else None)
    elif sys.argv[1]=='quick':
        endurance(exe,0)
    elif sys.argv[1] in ['hour','hour32']:
        endurance(exe,3600,sys.argv[1]=='hour32')
    else:
        lesson(exe)
        busy(exe,Path(Path('lab/corpus').read_text().strip()))
