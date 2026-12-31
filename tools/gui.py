"""생성한 자료만 사용하는 Windows 창 인수 시험. Python 표준 라이브러리 전용."""
import ctypes as C, ctypes.wintypes as W, os, sys, tempfile, subprocess, time, struct, zlib
from pathlib import Path
u=C.windll.user32
k=C.windll.kernel32
g=C.windll.gdi32
u.SetProcessDPIAware()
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
def snap(name):
    time.sleep(.15)
    r=W.RECT()
    u.GetClientRect(h,C.byref(r))
    w,b=r.right,r.bottom
    dc=u.GetDC(h); m=g.CreateCompatibleDC(dc);bmp=g.CreateCompatibleBitmap(dc,w,b);old=g.SelectObject(m,bmp)
    assert u.PrintWindow(h,m,3)
    # 캡처에서 경로가 나올 수 있는 입력 칸, 범위와 목록 경로 열을 가린다.
    for n in (2,8,5):
        u.GetWindowRect(ctl(n),C.byref(r));u.MapWindowPoints(0,h,C.byref(r),2)
        if n==5:r.left+=558
        if r.left<r.right:g.PatBlt(m,r.left,r.top,r.right-r.left,r.bottom-r.top,0x00ff0062)
    g.SelectObject(m,old)
    raw=C.create_string_buffer(w*b*4)
    header=struct.pack('<IiiHHIIiiII',40,w,-b,1,32,0,0,0,0,0,0)
    assert g.GetDIBits(m,bmp,0,b,raw,header,0)
    out=bytearray()
    for i in range(b):
        row=raw[i*w*4:(i+1)*w*4]
        rgb=bytearray(w*3);rgb[::3]=row[2::4];rgb[1::3]=row[1::4];rgb[2::3]=row[::4];out+=b'\0'+rgb
    def chunk(t,d):return struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    Path('evidence/'+name+'.png').write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,b,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(out))+chunk(b'IEND',b''))
    g.DeleteObject(bmp);g.DeleteDC(m);u.ReleaseDC(h,dc)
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
    put(2,a);click(4);done()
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
        click(35);done('선택 0개')
        click(35);done('선택 2개')
    click(10);done()
    click(17);wait(lambda:'취소' in get(7))
    click(15);done('결과 8개')
if __name__=='__main__':
    a,b,logical,allocated=fixture()
    h=0
    start=time.perf_counter()
    proc=subprocess.Popen([sys.argv[1]])
    try:test()
    finally:
        if h:u.PostMessageW(h,16,0,0)
        try:print('종료',proc.wait(4))
        except subprocess.TimeoutExpired:proc.terminate();proc.wait()

