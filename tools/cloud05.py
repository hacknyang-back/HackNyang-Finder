"""진짜 클라우드 표시. lab 안에 임시 동기화 폴더를 등록하고 자리표만 만든 뒤, 시험이 끝나면 등록을 푼다.
실제 OneDrive는 건드리지 않는다. 내려받기를 요청하는지도 센다."""
import shutil, uuid
from home import *
import stage
cld = C.WinDLL('cldapi')
class REG(C.Structure): _fields_ = [('size', W.ULONG), ('name', W.LPCWSTR), ('ver', W.LPCWSTR), ('id', P), ('idlen', W.DWORD), ('fid', P), ('fidlen', W.DWORD), ('guid', C.c_byte*16)]
class POL(C.Structure): _fields_ = [('size', W.ULONG), ('hyd', W.USHORT), ('hydm', W.USHORT), ('pop', W.USHORT), ('popm', W.USHORT), ('insync', W.DWORD), ('hard', W.DWORD), ('mgmt', W.DWORD)]
class META(C.Structure): _fields_ = [('c', C.c_int64), ('a', C.c_int64), ('w', C.c_int64), ('ch', C.c_int64), ('attrs', W.DWORD), ('pad', W.DWORD), ('fsize', C.c_int64)]
class PH(C.Structure): _fields_ = [('name', W.LPCWSTR), ('meta', META), ('id', P), ('idlen', W.DWORD), ('flags', W.DWORD), ('result', C.c_long), ('usn', C.c_int64)]
class CBR(C.Structure): _fields_ = [('type', W.DWORD), ('fn', P)]
L = ROOT/'lab/cloud05'; shutil.rmtree(L, ignore_errors=True); S = stage.desk(L/'PC'); R = S/'문서'
cld.CfUnregisterSyncRoot.argtypes = [W.LPCWSTR]
asked = []
CB = C.WINFUNCTYPE(None, P, P)
def fetch(info, par): asked.append(1)
keep = CB(fetch)
table = (CBR*2)((0, C.cast(keep, P)), (0xffffffff, None))  # FETCH_DATA
reg = REG(C.sizeof(REG), 'FinderLabTest', '1', None, 0, None, 0, (C.c_byte*16).from_buffer_copy(uuid.uuid4().bytes))
pol = POL(C.sizeof(POL), 2, 0, 3, 0, 0, 0, 0)  # 전체 내려받기, 자리표는 항상 다 있음
r = cld.CfRegisterSyncRoot(C.c_wchar_p(str(R)), C.byref(reg), C.byref(pol), 0); assert r == 0, hex(r & 0xffffffff)
key = C.c_int64()
try:
    r = cld.CfConnectSyncRoot(C.c_wchar_p(str(R)), table, None, 0, C.byref(key)); assert r == 0, hex(r & 0xffffffff)
    now = int((time.time()+11644473600)*1e7); ident = C.create_string_buffer(b'x')
    def holder(base, name, size, folder=False):
        p = PH(name, META(now, now, now, now, 0x10 if folder else 0x80, 0, size), C.cast(ident, P), 1, 2 | (1 if folder else 0), 0, 0)
        n = W.DWORD(); r = cld.CfCreatePlaceholders(C.c_wchar_p(str(base)), C.byref(p), 1, 0, C.byref(n)); assert r == 0, (name, hex(r & 0xffffffff))
    holder(R, '구름 수업 자료.pptx', 50_000); holder(R, '구름 폴더', 0, True); holder(R/'구름 폴더', '안쪽 구름.docx', 9000)
    (R/'구름 폴더/내려받은 메모.txt').write_text('이미내려받은본문', encoding='utf8')
    a = (R/'구름 수업 자료.pptx').stat().st_file_attributes
    with Finder(L/'data', S) as f:
        until(lambda: f.seen(47), '첫 화면'); f.click(47); until(lambda: f.seen(52), '키'); f.click(52)
        print(f.find('구름 수업')); time.sleep(.5); f.snap(L/'cloud.png'); print(f.find('안쪽 구름')); print(f.find('이미내려받은본문', limit=15)); time.sleep(2)
        f.do(33); time.sleep(.5); print(f.text(208)); f.quit()
    b = (R/'구름 수업 자료.pptx').stat().st_file_attributes
    print('속성', hex(a), '->', hex(b), '내려받기 요청', len(asked)); assert not asked and b & 0x400000
finally:
    if key.value: cld.CfDisconnectSyncRoot(key)
    print('등록 풀기', cld.CfUnregisterSyncRoot(str(R)))
