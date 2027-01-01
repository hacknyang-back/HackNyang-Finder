"""색을 독립 정답으로 써서 스크롤 뒤 실제 목록의 타일과 선택 경로를 대조한다."""
import ctypes as C, ctypes.wintypes as W, struct, zlib, tempfile, time
from pathlib import Path
from measure08 import g, start, close, snapshot, command, resources

def png(color):
    def chunk(t,data):
        return struct.pack('>I',len(data))+t+data+struct.pack('>I',zlib.crc32(t+data))
    return (b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',32,32,8,2,0,0,0))+
            chunk(b'IDAT',zlib.compress((b'\0'+color*32)*32))+chunk(b'IEND',b''))

def pixels(view, colors):
    r=W.RECT()
    g.u.GetClientRect(view,C.byref(r))
    dc=g.u.GetDC(view)
    m=g.g.CreateCompatibleDC(dc)
    bmp=g.g.CreateCompatibleBitmap(dc,r.right,r.bottom)
    old=g.g.SelectObject(m,bmp)
    found={}
    try:
        if not g.u.PrintWindow(view,m,3):
            print('직접 캡처 실패 · 목록에 WM_PRINTCLIENT 요청',flush=True)
            g.u.SendMessageW(view,0x318,m,12)
        for y in range(16,r.bottom-10,42):
            for x in range(16,r.right-10,42):
                color=g.g.GetPixel(m,x,y)
                if color in colors:
                    found[colors[color]]=(x,y)
    finally:
        g.g.SelectObject(m,old)
        g.g.DeleteObject(bmp)
        g.g.DeleteDC(m)
        g.u.ReleaseDC(view,dc)
    return found

def main():
    base=Path(tempfile.mkdtemp(dir='lab')).resolve()
    colors={}
    for i in range(135):
        rgb=bytes([i+31,64+(i%6)*30,177])
        name=f'사진{i:03}.png'
        (base/name).write_bytes(png(rgb))
        colors[int.from_bytes(rgb,'little')]=name
    before=snapshot(base)
    start(Path('target/release/HackNyangFinder.exe').resolve())
    observed=set()
    try:
        g.put(2,base)
        g.click(4)
        g.wait(lambda:g.count()==135 and '완료' in g.get(7))
        command(126)
        g.wait(lambda:'사진 격자' in g.get(7))
        v=g.ctl(5)
        for i in [100,3,133,63,7,128,19,98,0]:
            g.u.SendMessageW(v,4115,i,0)
        for target in [0,41,62,83,104,125,134,9,96,3]:
            g.u.SendMessageW(v,4115,target,0)
            time.sleep(1.6)
            visible=g.wait(lambda:pixels(v,colors),4)
            assert visible,(target,g.get(7))
            for expected,(x,y) in visible.items():
                if expected in observed and len(observed)<97: continue
                assert g.u.PostMessageW(v,513,1,x+(y<<16))
                assert g.u.PostMessageW(v,514,0,x+(y<<16))
                g.wait(lambda:expected in g.get(9),2)
                observed.add(expected)
            print('스크롤',target,'대조',len(visible),'누계',len(observed),resources()['gdi'],flush=True)
        assert len(observed)>96
    finally:
        close()
        assert before==snapshot(base)

if __name__=='__main__':
    main()
