"""12장의 표를 잰다. 이름 10만 개와 1만 개짜리 가짜 폴더를 lab에 만든다."""
import json, shutil, statistics as st, sys
from home import *
class MEM(C.Structure): _fields_ = [('cb', W.DWORD), ('pf', W.DWORD)] + [(n, C.c_size_t) for n in ('peak', 'ws', 'a', 'b', 'c', 'd', 'page', 'ppage', 'private')]
k.K32GetProcessMemoryInfo.argtypes = [P, P, W.DWORD]; k.GetProcessTimes.argtypes = [P, P, P, P, P]
def mem(f):
    m = MEM(); m.cb = C.sizeof(m); k.K32GetProcessMemoryInfo(P(int(f.p._handle)), C.byref(m), m.cb); return m.private/2**20, m.ws/2**20
def cpu(f):
    a = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(P(int(f.p._handle)), *[C.byref(x) for x in a])
    return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) for x in a[2:])/1e7
def busy(sec=2):
    a = [W.FILETIME() for _ in range(3)]; r = lambda: (k.GetSystemTimes(*[C.byref(x) for x in a]), [x.dwHighDateTime << 32 | x.dwLowDateTime for x in a])[1]
    p = r(); time.sleep(sec); q = r(); idle = q[0]-p[0]; return 100*(1-idle/((q[1]-p[1])+(q[2]-p[2])))
WORDS = '도커 수업 네트워크 과제 실습 안내 계획 사진 정리 보고서 회의록 영수증 강의 자료 학생 명단 시험 문제 답안 여행 가족 음악 영상 설치 백업 노트 일정 예산 계약 견적'.split()
EXT = 'pptx docx hwp hwpx xlsx pdf txt jpg png mp4 mp3 zip'.split()
def many(root, n):
    mark = root/'다 만듦'
    if mark.exists(): return
    shutil.rmtree(root, ignore_errors=True)
    for d in range(n//500):
        q = root/'문서'/f'{WORDS[d % len(WORDS)]} 묶음 {d//20}'/f'{d:03}'; q.mkdir(parents=True)
        for i in range(500):
            x = d*500+i; open(q/f'{WORDS[x % 30]} {WORDS[x*7 % 30]} {WORDS[x*13 % 29]} {x}.{EXT[x % 12]}', 'w').close()
    for s in ('바탕화면', '다운로드', '사진', '드라이브'): (root/s).mkdir()
    mark.write_text('')
def main(n, runs=7):
    S = ROOT/f'lab/many{n}'; D = ROOT/f'lab/speed{n}'; many(S, n); shutil.rmtree(D, ignore_errors=True); r = {'개수': n, '재는 동안 PC 사용률 %': round(busy())}
    with Finder(D, S) as f:
        until(lambda: f.seen(47), '첫 화면'); f.check(45, False); f.click(47); t = time.perf_counter(); until(lambda: f.seen(52), '키'); f.click(52)
        f.type('도커'); until(lambda: f.count() >= sum(x % 30 == 0 or x*13 % 29 == 0 for x in range(n)), '이름 모두', 120); r['처음 이름 다 읽기 초'] = round(time.perf_counter()-t, 1); time.sleep(3); f.quit(60)
    first, hit = [], []
    for _ in range(runs):
        with Finder(D, S, look='light,200') as f:
            until(lambda: f.seen() and f.seen(EDIT), '입력칸'); first.append((time.perf_counter()-f.t0)*1000)
            f.type('도커'); until(f.count, '첫 결과'); hit.append((time.perf_counter()-f.t0)*1000); time.sleep(.8); f.quit(60)
    r['첫 입력까지 ms'] = [round(st.median(first)), round(max(first))]; r['다시 켜서 첫 결과까지 ms'] = [round(st.median(hit)), round(max(hit))]
    with Finder(D, S, '--quiet', look='light,200') as f:
        time.sleep(8); r['목록 디스크 MB'] = round(sum(p.stat().st_size for p in D.iterdir())/2**20, 1)
        r['가만히 메모리 MB (전용, 작업 집합)'] = [round(x, 1) for x in mem(f)]
        a = cpu(f); time.sleep(30); r['가만히 CPU %'] = round((cpu(f)-a)/30*100/16, 4)
        pop = []
        for _ in range(20):
            t = time.perf_counter(); u.PostMessageW(f.h, 0x312, 1, 0); until(f.seen, '창'); until(f.count, '목록'); pop.append((time.perf_counter()-t)*1000); time.sleep(.15); f.do(CLOSE); until(lambda: not f.seen(), '닫기'); time.sleep(.05)
        r['단축키부터 창까지 ms'] = [round(st.median(pop)), round(max(pop))]
        f.do(FOCUS); until(f.seen, '창'); re, qs = [], ['도커', '수업 과제', 'ㄷㅋ', '안내 계획', 'tndjq', 'ㅅㅇ 사진', '회의록', '여행 영상']
        for i in range(40):
            c0 = f.count(); q = qs[i % 8]; t = time.perf_counter(); f.type(q); until(lambda: f.count() != c0 and f.count(), q); re.append((time.perf_counter()-t)*1000); time.sleep(.05)
        r['다시 찾기 ms'] = [round(st.median(re)), round(max(re))]; r['찾은 뒤 메모리 MB'] = round(mem(f)[0], 1); f.quit(60)
    r['실행 파일 MB'] = round(EXE.stat().st_size/2**20, 2)
    print(json.dumps(r, ensure_ascii=False)); (ROOT/f'lab/speed{n}.json').write_text(json.dumps(r, ensure_ascii=False), encoding='utf8')
for n in map(int, sys.argv[1:] or [10000, 100000]): main(n)
