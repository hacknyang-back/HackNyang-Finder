"""직접 만든 슬라이드, MP4와 작은 메모리 표본만 사용한다."""
import ctypes as ct, ctypes.wintypes as wt
import os,struct,zlib,subprocess,sys,tempfile,time
from pathlib import Path
import gui as g
os.environ.setdefault('FINDER_EVIDENCE','E/')
exe=Path(sys.argv[1]).resolve()
base=Path(tempfile.mkdtemp(dir='lab')).resolve()
subprocess.run(['lab/make_visual.exe',base],check=True)

def chunk(name,data):
    return struct.pack('>I',len(data))+name+data+struct.pack('>I',zlib.crc32(name+data))
def png(w,h,rgba=b'',extra=b''):
    head=struct.pack('>IIBBBBB',w,h,8,6,0,0,0)
    rows=b''.join(b'\0'+rgba[y*4*w:(y+1)*4*w] for y in range(h)) if rgba else b''
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',head)+extra+chunk(b'IDAT',zlib.compress(rows))+chunk(b'IEND',b'')
def decode(data,ext):
    return subprocess.run([exe,'--visual',ext],input=data,capture_output=True,timeout=15,check=True).stdout
def raw(name):return (base/name).read_bytes()
def viewer():
    result=[]
    @ct.WINFUNCTYPE(wt.BOOL,wt.HWND,wt.LPARAM)
    def cb(h,_):
        pid=wt.DWORD()
        g.u.GetWindowThreadProcessId(h,ct.byref(pid))
        if pid.value==g.proc.pid and g.u.IsWindowVisible(h):
            n=ct.create_unicode_buffer(80)
            g.u.GetClassNameW(h,n,80)
            if n.value=='FinderCompare':result.append(h)
        return 1
    g.u.EnumWindows(cb,0)
    return result[0] if result else None
def compare(case,a,b,expected,shot=None,video=False,audio=False):
    d=Path(tempfile.mkdtemp(dir=base))
    ext='mp4' if video else 'jpg' if a[:2]==b'\xff\xd8' else 'png'
    files={d/('A 실습.'+ext):a,d/('B 실습.'+ext):b}
    for path,data in files.items():path.write_bytes(data)
    g.h=0;g.proc=subprocess.Popen([exe],cwd=exe.parent)
    try:
        g.h=g.wait(g.window);g.u.MoveWindow(g.h,0,0,1240,770,True)
        g.put(2,d);g.click(4);g.wait(lambda:g.count()==2 and '완료' in g.get(7))
        if audio:g.click(54)
        g.click(61 if video else 60)
        g.wait(lambda:any(s in g.get(7) for s in ['후보 제외','읽지 못함','없는 빌드']),40)
        result=g.get(7);note=g.get(9)
        print(case,result,' '.join(note.splitlines()[7:10]),flush=True)
        assert expected in result,(case,result,note[:300])
        if audio:assert '음향 ·' in note
        if shot and '--without' not in sys.argv:
            g.snap(shot+'-result')
            if '후보 제외' in result:
                g.click(62);main=g.h
                try:
                    g.h=g.wait(viewer)
                    g.u.MoveWindow(g.h,0,0,1152,570,True)
                    if video:
                        for _ in range(5):g.click(6)
                        g.click(5)
                    g.snap(shot,False)
                    g.click(4);g.wait(lambda:g.get(4)=='B 보기')
                    if not video:g.u.SendMessageW(g.h,0x201,1,(251<<16)|226)
                    g.snap(shot+'-diff',False)
                    g.click(1);g.click(2);g.click(3);g.click(7)
                    g.wait(lambda:not viewer())
                finally:g.h=main
        g.click(31);g.wait(lambda:'선택 0개' in g.get(7));assert g.count()==0
        assert len(list(d.iterdir()))==2 and all(p.read_bytes()==v for p,v in files.items())
    finally:
        if g.h:g.u.PostMessageW(g.h,16,0,0)
        try:assert g.proc.wait(5)==0
        except subprocess.TimeoutExpired:g.proc.terminate();raise

a=raw('base.png')
changed=a[:-12]+chunk(b'tEXt',b'Title\0lab')+a[-12:]
compare('저장 정보만 변경',a,changed,'같은 픽셀')
compare('명령 한 글자',a,raw('command.png'),'별도 그림','command')
compare('IP 한 자리',a,raw('ip.png'),'별도 그림','ip')
rgba=bytes([200,30,40,255,40,170,200,80,10,22,33,0,255,255,255,255])
tiny=png(2,2,rgba)
compare('투명도 한 단계',tiny,png(2,2,rgba[:7]+bytes([81])+rgba[8:]),'별도 그림')
b=decode(a,'png')
assert b[0]==1 and len(b)==73+512*288*4
rgba=bytearray(b[73:]);rgba[0::4],rgba[2::4]=rgba[2::4],rgba[0::4]
larger=b''.join(b''.join(rgba[j:j+4]*2 for j in range(y*2048,(y+1)*2048,4))*2 for y in range(288))
compare('두 배 확대',a,png(1024,576,larger),'크기 변경 후보','resize')
compare('JPEG 품질 차이',raw('high.jpg'),raw('low.jpg'),'다시 압축','jpeg')
exif=b'Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0'
jpg=raw('high.jpg')
rot=decode(jpg[:2]+b'\xff\xe1'+struct.pack('>H',len(exif)+2)+exif+jpg[2:],'jpg')
assert rot[0]==1 and struct.unpack('<3I',rot[1:13])==(512,288,6)
assert struct.unpack('<3I',decode(png(2,2,bytes(16),chunk(b'eXIf',exif[6:])), 'png')[1:13])==(2,2,6)
print('JPEG와 PNG EXIF 방향 6 읽음')
compare('PNG 잘림',a,a[:-1],'손상','damage')
compare('PNG 10억 픽셀',a,png(50000,20000),'너무 큽니다','large')
compare('JPEG 잘림',jpg,jpg[:-5],'손상')
v=raw('start.mp4')
if '--without' in sys.argv:
    compare('영상 제외 빌드',v,raw('opening.mp4'),'없는 빌드',video=True)
else:
    compare('도입부만 일치',v,raw('opening.mp4'),'도입부만','opening',True,True)
    compare('자막만 변경',v,raw('sub.mp4'),'자막 변경','subtitles',True,True)
    compare('중간 5초만 일치',v,raw('part.mp4'),'일부 구간','part',True)
    compare('재생 시간 단축',v,raw('short.mp4'),'길이 다름',video=True)
    marker=b'url '+bytes([0,0,0,1])
    assert marker in v
    compare('MP4 외부 데이터 참조',v,v.replace(marker,b'url '+bytes(4),1),'외부 파일',video=True)
    compare('손상된 MP4',v,v[:50],'읽지 못함',video=True)
print('정리 선택 0개 · 원본 이름과 바이트 보존 · 종료 0')
