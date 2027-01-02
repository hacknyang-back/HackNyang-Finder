"""v0.5.0 시험. 가짜 PC(lab)에서 실제 실행 파일을 움직인다. 창은 앞으로 나오지 않는다."""
import json, os, re, shutil, sys, time
from home import *
import stage
L = ROOT/'lab/check05'
out = []
def ok(name, fn):
    t = time.perf_counter()
    try: v = fn(); out.append((name, '통과', v if isinstance(v, str) else ''))
    except Exception as e: out.append((name, '실패', f'{type(e).__name__}: {e}'[:400]))
    print(out[-1][1], name, out[-1][2], f'({time.perf_counter()-t:.1f}s)', flush=True)
def names(rows): return [r.split(', ')[0] for r in rows]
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
def start(f):
    until(lambda: f.seen(47), '첫 화면'); f.click(47); until(lambda: f.seen(52), '단축키 화면'); f.click(52); until(lambda: f.seen(LIST), '목록')
def quiet(f, q): f.type(q); time.sleep(.6); return f.rows()

def main():
    shutil.rmtree(L, ignore_errors=True); S = stage.desk(L/'PC'); D = L/'data'
    w = S/'다운로드'
    (w/'id_rsa').write_text('비밀열쇠본문', encoding='utf8'); (w/'.env').write_text('비밀열쇠본문', encoding='utf8')
    (w/'비밀.pem').write_text('비밀열쇠본문', encoding='utf8'); (w/'login history key chat.txt').write_text('평범한메모본문', encoding='utf8')
    mark = L/'열렸음.txt'; (w/'실행 시험.vbs').write_text(f'CreateObject("Scripting.FileSystemObject").CreateTextFile("{mark}").Close', encoding='utf-16')
    with Finder(D, S) as f:
        def first():
            until(lambda: f.seen(47), '첫 화면')
            assert not (D/'list.dat').exists() and f.count() == 0, '시작 전에 읽음'
            start(f); return '시작 전에는 읽지 않음'
        ok('처음 켠 화면에서 시작', first)
        ok('초성 ㄷㅋ', lambda: names(f.find('ㄷㅋ', lambda r: len(r) >= 4))[0])
        def read(): until(lambda: len(f.find('서브넷')) >= 2, '본문'); time.sleep(1)
        ok('문서 속 글자 읽기', read)
        for q, want in [('ㄷㅋ 수업', '도커 수업 3일차.pptx'), ('ehzj', '도커 수업 3일차.pptx'), ('수업도커 3', '도커 수업 3일차.pptx'), ('발음 없는', None),
                        ('애차ㄷㄱ', '도커 수업 3일차.pptx'), ('층으로', '도커 수업 3일차.pptx'), ('포트 번호', '도커 수업 3일차.pptx'), ('김하늘', '출석부.xlsx'), ('붙여넣기', 'keyboard 단축키 모음.txt'), ('평범한메모', 'login history key chat.txt')]:
            def one(q=q, want=want):
                if want is None: assert not quiet(f, q); return '없음'
                r = f.find(q, lambda r: want in names(r)); return next(x for x in r if x.startswith(want))
            ok(f'찾기 {q!r}', one)
        ok('비밀 파일은 이름만', lambda: (lambda r, b: (_ for _ in ()).throw(AssertionError(b)) if b or not r else None)(f.find('id_rsa'), quiet(f, '비밀열쇠본문')))
        def live():
            p = S/'바탕화면/방금 만든 파일.txt'; p.write_text('새로운본문입니다', encoding='utf8'); t = time.perf_counter()
            f.find('방금 만든'); a = time.perf_counter()-t
            f.find('새로운본문'); q = S/'바탕화면/이름 바꿈.txt'; p.rename(q); f.find('이름 바꿈'); f.find('새로운본문', lambda r: names(r) == ['이름 바꿈.txt'])
            q.unlink(); f.type('이름 바꿈'); until(lambda: not f.rows(), '지운 파일'); return f'만든 파일이 {a*1000:.0f} ms 뒤 나옴'
        ok('켜진 동안 바뀐 것', live)
        def ask():
            f.find('실행 시험'); time.sleep(.3); f.key(13); h = until(lambda: dialog(f), '물음'); time.sleep(.2); assert not mark.exists()
            u.PostMessageW(h, 0x466, 2, 0); until(lambda: not dialog(f), '닫기'); time.sleep(.5); assert not mark.exists(), '묻기만 했는데 열림'
            f.key(13); answer(f, 1); until(mark.exists, '열기'); return '묻고, 그만두면 안 열고, 열기를 고르면 열림'
        ok('실행되는 파일은 묻고 연다', ask)
        def second():
            f.do(CLOSE) if False else None
            p = subprocess.run([str(EXE), '--data', str(D), '--stage', str(S), '--behind'], timeout=10); assert p.returncode == 0 and f.p.poll() is None
        ok('두 번 켜도 하나', second)
        def net():
            t = subprocess.run(['netstat', '-ano'], capture_output=True).stdout.decode('cp949', 'replace')
            assert not [l for l in t.splitlines() if l.split()[-1:] == [str(f.p.pid)]]
        ok('인터넷 연결 없음', net)
        time.sleep(1); f.quit()
    def plain():
        for p in D.rglob('*'):
            if p.is_file():
                b = p.read_bytes()
                for s in ('도커', '출석부', '컨테이너', '다운로드', '바탕화면'):
                    for e in ('utf8', 'utf-16le', 'cp949'): assert s.encode(e) not in b, (p.name, s)
        return ', '.join(sorted(p.name for p in D.iterdir()))
    ok('저장된 목록에 글자가 그대로 보이지 않음', plain)
    def again():
        (S/'문서/꺼진 동안 생김.txt').write_text('a', encoding='utf8')
        with Finder(D, S) as f:
            f.find('층으로', limit=3); f.find('꺼진 동안'); f.quit()
    ok('껐다 켜면 지난 목록으로 바로 찾기', again)
    def cut():
        for n in range(5):
            f = Finder(D, S); time.sleep(.05 + n*.12); (S/f'문서/강제 {n}.txt').write_text('강제종료본문', encoding='utf8'); time.sleep(.1*n); f.kill()
        with Finder(D, S) as f: f.find('강제 4'); f.find('강제종료본문', lambda r: len(r) == 5); f.find('층으로'); f.quit()
    ok('강제로 다섯 번 꺼도 목록이 남음', cut)
    def broken():
        b = bytearray((D/'list.dat').read_bytes()); b[len(b)//2] ^= 1; (D/'list.dat').write_bytes(b)
        with Finder(D, S) as f:
            until(lambda: f.seen(EDIT), '창'); f.quit()
    ok('깨진 목록으로도 켜짐', broken)
    def clear():
        with Finder(D, S) as f:
            until(lambda: f.seen(), '창'); f.do(33); time.sleep(.3); f.do(78); answer(f, 1); until(lambda: f.seen(47), '첫 화면'); time.sleep(.3)
            left = [p.name for p in D.iterdir() if p.name == 'list.dat']; assert not left
            assert not [p for p in D.glob('text-*') if p.stat().st_size]; f.quit()
        assert (S/'문서/장보기.txt').exists()
    ok('목록 지우기', clear)
    def child():
        t = subprocess.run(['tasklist', '/fi', 'imagename eq HackNyangFinder.exe', '/fo', 'csv', '/nh'], capture_output=True).stdout.decode('cp949', 'replace')
        assert 'HackNyangFinder' not in t, t
    ok('남은 프로세스 없음', child)
    (L/'result.json').write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding='utf8')
    print(sum(o[1] == '통과' for o in out), '통과', sum(o[1] == '실패' for o in out), '실패')
main()
