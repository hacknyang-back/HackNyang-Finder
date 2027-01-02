"""파인더 창을 시험용 저장 위치와 가짜 폴더로 켜고 움직여 본다. 직접 켠 프로세스만 다룬다."""
import ctypes as C, ctypes.wintypes as W, struct, subprocess, time, zlib
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
EXE = Path(__import__("os").environ.get("FINDER_EXE", ROOT/"target/release/HackNyangFinder.exe"))
u, k, g = C.WinDLL('user32'), C.WinDLL('kernel32'), C.WinDLL('gdi32')
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
P = C.c_void_p
for f, a, r in [(u.SendMessageW, [W.HWND, W.UINT, P, P], C.c_ssize_t), (u.PostMessageW, [W.HWND, W.UINT, P, P], W.BOOL),
                (u.GetDlgItem, [W.HWND, C.c_int], W.HWND), (u.PrintWindow, [W.HWND, W.HDC, W.UINT], W.BOOL),
                (u.GetParent, [W.HWND], W.HWND), (u.IsWindowVisible, [W.HWND], W.BOOL),
                (g.CreateCompatibleDC, [W.HDC], W.HDC), (g.SelectObject, [W.HDC, P], P), (g.DeleteObject, [P], W.BOOL), (g.DeleteDC, [W.HDC], W.BOOL),
                (g.CreateDIBSection, [W.HDC, P, W.UINT, C.POINTER(P), P, W.DWORD], P),
                (k.VirtualAllocEx, [P, P, C.c_size_t, W.DWORD, W.DWORD], P), (k.VirtualFreeEx, [P, P, C.c_size_t, W.DWORD], W.BOOL),
                (k.WriteProcessMemory, [P, P, P, C.c_size_t, P], W.BOOL), (k.ReadProcessMemory, [P, P, P, C.c_size_t, P], W.BOOL)]:
    f.argtypes, f.restype = a, r
EDIT, LIST, SORT = 10, 11, 25
OPEN, REVEAL, COPY, COPY_PATH, CLOSE, MORE, WINDOW, QUIT, FOCUS = 100, 101, 102, 103, 104, 105, 106, 108, 111

def until(fn, what, limit=20):
    end = time.perf_counter() + limit
    while time.perf_counter() < end:
        v = fn()
        if v: return v
        time.sleep(.004)
    raise AssertionError('시간 초과: ' + what)

class Finder:
    def __init__(self, data, stage, *more, look='light,100', behind=True, exe=EXE):
        args = [str(exe), '--data', str(data), '--stage', str(stage), *(['--behind'] if behind else []), '--look', look, *more]
        self.t0 = time.perf_counter()
        self.p = subprocess.Popen(args)
        self.h = None
        try: self.h = until(self.window, '창')
        except AssertionError: self.kill(); raise
    def window(self):
        out = []
        @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
        def cb(h, _):
            pid = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(pid))
            if pid.value == self.p.pid:
                b = C.create_unicode_buffer(64); u.GetClassNameW(h, b, 64)
                if b.value == 'HackNyangFinderHome' and u.GetPropW(h, 'FinderStore'): out.append(h)
            return 1
        u.EnumWindows(cb, 0)
        if self.p.poll() is not None: raise AssertionError(f'먼저 꺼짐 {self.p.returncode}')
        return out and out[0]
    def ctl(self, n): return u.GetDlgItem(self.h, n)
    def seen(self, n=None): return bool(u.IsWindowVisible(self.ctl(n) if n else self.h))
    def text(self, n):
        b = C.create_unicode_buffer(4096); u.SendMessageW(self.ctl(n), 13, 4096, C.addressof(b)); return b.value
    def type(self, s):
        b = C.create_unicode_buffer(s); u.SendMessageW(self.ctl(EDIT), 12, 0, C.addressof(b))
    def do(self, n): u.PostMessageW(self.h, 0x111, n, 0)
    def click(self, n): u.PostMessageW(self.ctl(n), 0xf5, 0, 0)
    def key(self, vk, n=EDIT): u.PostMessageW(self.ctl(n), 0x100, vk, 0)
    def check(self, n, on): u.SendMessageW(self.ctl(n), 0xf1, int(on), 0)
    def count(self): return u.SendMessageW(self.ctl(LIST), 0x1004, 0, 0) if self.seen(LIST) else 0
    def picked(self): return u.SendMessageW(self.ctl(LIST), 0x100c, C.c_void_p(-1), 2)
    def rows(self, n=20, which=LIST):
        """목록 컨트롤이 화면 읽기 프로그램에 내놓는 글을 그대로 읽는다."""
        out, h = [], self.ctl(which)
        # 직접 켠 자식 프로세스라서 Popen의 핸들을 쓴다.
        ph = P(int(self.p._handle))
        m = k.VirtualAllocEx(ph, None, 8192, 0x3000, 4)
        try:
            for i in range(min(n, u.SendMessageW(h, 0x1004, 0, 0))):
                item = struct.pack('<IiiIIIQiiqiiIIQQi4x', 1, i, 0, 0, 0, 0, m + 1024, 3000, 0, 0, 0, 0, 0, 0, 0, 0, 0)
                k.WriteProcessMemory(ph, m, item, len(item), None)
                got = u.SendMessageW(h, 0x1073, i, m)
                b = C.create_string_buffer(6000); k.ReadProcessMemory(ph, m + 1024, b, 6000, None)
                out.append(b.raw[:got*2].decode('utf-16le'))
        finally: k.VirtualFreeEx(ph, m, 0, 0x8000)
        return out
    def find(self, s, ok=None, limit=10):
        self.type(s); ok = ok or (lambda r: r)
        return until(lambda: (lambda r: r if ok(r) else None)(self.rows()), f'{s!r} 결과 {self.rows()[:5]}', limit)
    def snap(self, path, whole=False):
        time.sleep(.25)
        r = W.RECT(); (u.GetWindowRect if whole else u.GetClientRect)(self.h, C.byref(r)); w, h = r.right-r.left, r.bottom-r.top
        m = g.CreateCompatibleDC(None); bits = P()
        bmp = g.CreateDIBSection(m, struct.pack('<IiiHHIIiiII', 40, w, -h, 1, 32, 0, w*h*4, 0, 0, 0, 0), 0, C.byref(bits), None, 0)
        old = g.SelectObject(m, bmp)
        try:
            assert u.PrintWindow(self.h, m, 2 if whole else 3); g.GdiFlush(); raw = C.string_at(bits.value, w*h*4)
        finally: g.SelectObject(m, old); g.DeleteObject(bmp); g.DeleteDC(m)
        px = bytearray(w*h*3); px[0::3], px[1::3], px[2::3] = raw[2::4], raw[1::4], raw[0::4]
        rows = b''.join(b'\0' + px[y*w*3:(y+1)*w*3] for y in range(h))
        chunk = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t+d))
        Path(path).parent.mkdir(parents=True, exist_ok=True)
        Path(path).write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows, 6)) + chunk(b'IEND', b''))
        return path
    def quit(self, limit=15):
        u.PostMessageW(self.h, 0x111, QUIT, 0); self.p.wait(limit); return self.p.returncode
    def kill(self):
        if self.p.poll() is None: self.p.kill()
        self.p.wait(10)
    def __enter__(self): return self
    def __exit__(self, *_): self.kill()
def dialog(f):
    """파인더가 띄운 물음 창."""
    hit = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(h, _):
        pid = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(pid))
        b = C.create_unicode_buffer(64); u.GetClassNameW(h, b, 64)
        if pid.value == f.p.pid and b.value == '#32770' and u.IsWindowVisible(h): hit.append(h)
        return 1
    u.EnumWindows(cb, 0)
    return hit and hit[0]
def answer(f, n): h = until(lambda: dialog(f), '물음 창'); u.PostMessageW(h, 0x466, 1000+n, 0); until(lambda: not dialog(f), '물음 창 닫기')
