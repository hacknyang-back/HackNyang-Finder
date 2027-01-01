"""생성한 자료만 사용하는 Windows 창 인수 시험. Python 표준 라이브러리 전용."""
from metrics import sample
import ctypes as C, ctypes.wintypes as W, os, sys, tempfile, subprocess, time, struct, zlib
from pathlib import Path
u=C.windll.user32
k=C.windll.kernel32
g=C.windll.gdi32
u.SetProcessDPIAware()
# x64 핸들과 포인터를 Python 기본 32비트 정수로 자르지 않는다.
u.GetDC.argtypes=[W.HWND]
u.GetDC.restype=W.HDC
u.ReleaseDC.argtypes=[W.HWND,W.HDC]
g.CreateCompatibleBitmap.argtypes=[W.HDC,C.c_int,C.c_int]
g.CreateCompatibleBitmap.restype=W.HANDLE
g.GetPixel.argtypes=[W.HDC,C.c_int,C.c_int]
g.GetPixel.restype=W.DWORD
g.CreateCompatibleDC.argtypes=[W.HDC]
g.CreateCompatibleDC.restype=W.HDC
g.CreateDIBSection.argtypes=[W.HDC,C.c_void_p,W.UINT,C.POINTER(C.c_void_p),W.HANDLE,W.DWORD]
g.CreateDIBSection.restype=W.HANDLE
g.SelectObject.argtypes=[W.HDC,W.HANDLE]
g.SelectObject.restype=W.HANDLE
g.DeleteObject.argtypes=[W.HANDLE]
g.DeleteDC.argtypes=[W.HDC]
g.PatBlt.argtypes=[W.HDC,C.c_int,C.c_int,C.c_int,C.c_int,W.DWORD]
u.PrintWindow.argtypes=[W.HWND,W.HDC,W.UINT]
u.SendMessageW.argtypes=[W.HWND,W.UINT,W.WPARAM,W.LPARAM]
u.SendMessageW.restype=W.LPARAM
def wait(fn,timeout=7):
    end=time.perf_counter()+timeout
    while time.perf_counter()<end:
        x=fn()
        if x:return x
        time.sleep(.006)
    raise RuntimeError(('시간 초과',proc.poll(),get(7) if h else '창 없음'))
def window():
    result=[]
    @C.WINFUNCTYPE(W.BOOL,W.HWND,W.LPARAM)
    def cb(a,_):
        pid=W.DWORD()
        u.GetWindowThreadProcessId(a,C.byref(pid))
        if pid.value==proc.pid and u.IsWindowVisible(a):
            name=C.create_unicode_buffer(100)
            u.GetClassNameW(a,name,100)
            if name.value=='HackNyangFinder':result.append(a)
        return 1
    u.EnumWindows(cb,0)
    return result[0] if result else None
def ctl(n):return u.GetDlgItem(h,n)
def get(n):
    b=C.create_unicode_buffer(8192)
    u.SendMessageW(ctl(n),13,8192,C.addressof(b))
    return b.value
def put(n,s):
    v=C.create_unicode_buffer(str(s))
    u.SendMessageW(ctl(n),12,0,C.addressof(v))
def click(n):u.SendMessageW(ctl(n),245,0,0)
def count():return u.SendMessageW(ctl(5),4100,0,0)
def done(s='완료'):
    time.sleep(.105)
    wait(lambda:s in get(7))
    print(get(7),count())
def snap(name,mask=True,*,client_only=False,public_columns=False):
    time.sleep(.15)
    pid=W.DWORD()
    assert h and u.GetWindowThreadProcessId(h,C.byref(pid)) and pid.value==proc.pid
    r=W.RECT()
    assert u.GetClientRect(h,C.byref(r))
    w,b=r.right,r.bottom
    assert w>0 and b>0
    # 자체 창만 메모리 비트맵에 그린다. 실패 시에도 선택 개체와 DC를 반환한다.
    m=g.CreateCompatibleDC(0)
    assert m,'CreateCompatibleDC'
    bmp=old=None
    try:
        header=struct.pack('<IiiHHIIiiII',40,w,-b,1,32,0,w*b*4,0,0,0,0)
        bits=C.c_void_p()
        bmp=g.CreateDIBSection(m,header,0,C.byref(bits),None,0)
        assert bmp and bits.value,'CreateDIBSection'
        old=g.SelectObject(m,bmp)
        assert old and old!=C.c_void_p(-1).value,'SelectObject'
        # 마스크를 그리기 전에 실제 창 내용이 있는지 먼저 확인한다.
        for flags in ((1,3,1) if client_only else (3,1,3)):
            C.memset(bits.value,0,w*b*4)
            if u.PrintWindow(h,m,flags):
                g.GdiFlush()
                if len(set(C.string_at(bits.value,w*b*4)[1::4]))>1:
                    break
            print('자체 창 캡처 재시도',flags,flush=True)
            assert u.GetWindowThreadProcessId(h,C.byref(pid)) and pid.value==proc.pid
            u.RedrawWindow(h,None,None,0x185)  # 무효화 후 자식 창까지 즉시 다시 그린다.
            time.sleep(.2)
        else:
            raise AssertionError('PrintWindow 실패 또는 빈 화면')
        for n in ((2,8,5) if mask else ()):
            target=ctl(n)
            if target and u.IsWindowVisible(target):
                assert u.GetWindowRect(target,C.byref(r))
                u.MapWindowPoints(0,h,C.byref(r),2)
                if n==5:
                    if public_columns:
                        # 공개용 합성 수업 화면에서 경로 앞의 열만 표시한다.
                        assert not u.GetScrollPos(target,0)
                        widths=[u.SendMessageW(target,4125,i,0) for i in range(4)]
                        assert min(widths)>0
                        r.left+=sum(widths)
                    else:
                        r.left+=558
                if r.left<r.right:
                    assert g.PatBlt(m,r.left,r.top,r.right-r.left,r.bottom-r.top,0x00ff0062)
        g.GdiFlush()
        raw=C.string_at(bits.value,w*b*4)
        assert len(set(raw[1::4]))>1,'빈 창 캡처'
    finally:
        if old and old!=C.c_void_p(-1).value:g.SelectObject(m,old)
        if bmp:g.DeleteObject(bmp)
        g.DeleteDC(m)
    out=bytearray()
    for i in range(b):
        row=raw[i*w*4:(i+1)*w*4]
        rgb=bytearray(w*3);rgb[::3]=row[2::4];rgb[1::3]=row[1::4];rgb[2::3]=row[::4];out+=b'\0'+rgb
    def chunk(t,d):return struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    folder=Path(os.environ.get('FINDER_EVIDENCE_ROOT','lab/results'))
    dest=folder/(os.environ.get('FINDER_EVIDENCE','') if '/' not in name else '')/(name+'.png')
    dest.parent.mkdir(parents=True,exist_ok=True)
    dest.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,b,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(out))+chunk(b'IEND',b''))
def fixture():
    base=Path(tempfile.mkdtemp(dir='lab')).absolute()
    a=base/'정리';b=base/'보호';a.mkdir();b.mkdir()
    data=('도커 네트워크\n'*2048).encode()
    files={a/'도커 강의.txt':data,a/'도커 강의(1).txt':data,b/'실습 원본.txt':data,
           a/'교재.md':b'AAAA',b/'교재.md':b'BBBB',a/'고유 사진.jpg':b'x'*30001,b/'참고.md':b'abc'}
    for path,value in files.items():path.write_bytes(value)
    os.link(a/'고유 사진.jpg',a/'공용.jpg')
    # 생성 목록에서 직접 합산. 연결한 별칭은 사전에 넣지 않는다.
    import msvcrt
    alloc=0
    for path in files:
        with path.open('rb') as src:
            info=(C.c_longlong*7)()
            status=(C.c_longlong*2)()
            handle=msvcrt.get_osfhandle(src.fileno())
            assert C.windll.ntdll.NtQueryInformationFile(W.HANDLE(handle),status,info,56,34)==0
            assert info[5]==path.stat().st_size
            alloc+=info[4]
    return a,b,sum(map(len,files.values())),alloc
def test():
    global h
    h=wait(window)
    print('창 표시 ms',round((time.perf_counter()-start)*1000,2))
    u.MoveWindow(h,10,10,1240,770,True)
    wait(lambda:ctl(1))
    put(1,'검색');assert get(1)=='검색';put(1,'')
    print('입력 가능 ms',round((time.perf_counter()-start)*1000,2))
    time.sleep(.35)
    idle=sample(proc.pid);t=time.perf_counter()
    time.sleep(3)
    after=sample(proc.pid)
    print('빈 창',after)
    print('유휴 CPU 코어 1개 기준 %',round((after['cpu_ms']-idle['cpu_ms'])/(time.perf_counter()-t)/10,4))
    put(2,a);t=time.perf_counter();click(4)
    wait(lambda:count()>0)
    first=time.perf_counter()
    wait(lambda:'완료' in get(7))
    print('첫 결과 / 검사 완료 ms',round((first-t)*1000,2),round((time.perf_counter()-t)*1000,2))
    done()
    put(2,b);click(29);done()
    assert count()==8
    put(1,'ㄷㅋ');done('결과 2개');assert count()==2;snap('search')
    put(1,'');done('결과 8개')
    click(11);done('논리')
    print('독립 목록',logical,allocated)
    assert f'논리 {logical} B · 할당 {allocated} B' in get(7)
    snap('space')
    click(12);done('같은 경로');assert '다른 경로' in get(7) and 'A에만' in get(7) and 'B에만' in get(7)
    if ctl(13):
        click(13);done('후보 2개');snap('duplicates')
        click(31);done('선택 2개');assert count()==2;snap('plan')
        put(36,'1KiB');done('선택 1개')
        put(36,'');done('선택 2개')
        click(35);done('선택 0개')
        click(35);done('선택 2개')
    click(10);done()
    click(17);wait(lambda:'취소' in get(7))
    click(15);done('결과 8개')
    click(14);wait(lambda:get(14)=='기본 글씨')
    click(14);wait(lambda:get(14)=='글씨 크게')
    click(18)
    for d in (a,b):
        (d/'big.txt').write_bytes(b'q'*(4<<20))
    for n in range(60):(a/f'빈 파일{n}.txt').touch()
    click(15)
    wait(lambda:'완료' in get(7) and count()==70)
    u.SendMessageW(ctl(5),4115,69,0)
    assert u.SendMessageW(ctl(5),4135,0,0)>0
    click(13)
    wait(lambda:'검사 중' in get(7))
    time.sleep(.15)
    print('중복 검사 중',sample(proc.pid))
    click(16);wait(lambda:'일시 정지' in get(7))
    click(16)
    t=time.perf_counter();click(17);wait(lambda:'취소' in get(7))
    print('취소 피드백 ms',round((time.perf_counter()-t)*1000,2))
    wait(lambda:sample(proc.pid)['threads']<=after['threads'])
    print('작업 스레드 감소 확인 ms',round((time.perf_counter()-t)*1000,2))
    time.sleep(.55)
    print('취소 후',sample(proc.pid))
    click(18)
    for n in range(15):
        click(10);click(15);wait(lambda:count()==70 and '완료' in get(7))
        click(12);wait(lambda:'같은 경로' in get(7))
        click(17);wait(lambda:'취소' in get(7))
        if n in (0,9,14):
            time.sleep(.6);print('반복',n+1,sample(proc.pid))
    import _winapi
    loop=a/'loop'
    _winapi.CreateJunction(str(a),str(loop))
    try:
        click(10);click(15);wait(lambda:'링크·온라인 전용 1' in get(7) and count()==70)
        print('정션 루프 제외',get(7))
    finally:
        if os.path.isjunction(loop):os.rmdir(loop)
    click(19)
    click(10)
    put(2,a);click(4);wait(lambda:'완료' in get(7) and count()==66)
    put(1,'네트워크');click(22);wait(lambda:'완료' in get(7) and count()==2)
    print('평문 검색',get(7))
    put(1,'');click(10);wait(lambda:'결과 66개' in get(7))
    (a/'감시 변경.txt').write_text('watch',encoding='utf8')
    wait(lambda:'결과 67개' in get(7));print('감시 반영',get(7))
    put(1,'ㄷㅋ');wait(lambda:'결과 2개' in get(7))
    click(23);put(1,'감시');wait(lambda:'결과 1개' in get(7))
    click(24);wait(lambda:'결과 2개' in get(7))
    print('검색 조건 복구',get(7))
    u.MoveWindow(h,0,0,940,710,True)
    wait(lambda:not u.IsWindowVisible(ctl(9)))
    print('상세 접기, DPI',u.GetDpiForWindow(h))
    click(17);wait(lambda:'취소' in get(7))
if __name__=='__main__':
    a,b,logical,allocated=fixture()
    h=0
    start=time.perf_counter()
    binary=Path(sys.argv[1]).resolve()
    proc=subprocess.Popen([str(binary)],cwd=binary.parent)
    try:test()
    finally:
        if h:u.PostMessageW(h,16,0,0)
        try:print('종료',proc.wait(4))
        except subprocess.TimeoutExpired:proc.terminate();proc.wait()


