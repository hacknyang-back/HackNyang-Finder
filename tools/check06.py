"""정리 시험. 파일 1,000개를 만들어 치우고, 중간에 강제로 끄고, 이어서 하고, 모두 되돌려 처음과 견준다."""
import hashlib, os, random, shutil, subprocess, sys
import bin as trash
from home import *
from stage import desk
HEAD, LINE, TITLE, LEAD, WILL = 210, 211, 200, 201, 212
CARDS, TAB, NLIST = [142, 143, 144, 145], 31, 160
PAST, BACK, GO, ALL, STOP, RESUME, UNDO, EMPTY, OKAY, DOWN = 146, 147, 148, 149, 150, 151, 152, 153, 155, 141
VAULT = '파인더 보관함'; OLD = time.time() - 120*86400
results = []
def ok(name, yes, more=''):
    results.append(bool(yes)); print('통과' if yes else '실패', name, more, flush=True)
def fact(root):
    """모든 경로와 SHA-256, 수정 시각, 인터넷에서 받은 표시."""
    out = {}
    for p in sorted(root.rglob('*')):
        k = str(p.relative_to(root))
        if p.is_dir(): out[k] = None; continue
        try: zone = open(str(p) + ':Zone.Identifier', 'rb').read()
        except OSError: zone = None
        out[k] = (hashlib.sha256(p.read_bytes()).hexdigest(), p.stat().st_mtime_ns, zone)
    return out
def thousand(down):
    rnd = random.Random(6); n = 0
    def put(p, data, zone=False):
        nonlocal n
        p.parent.mkdir(parents=True, exist_ok=True); p.write_bytes(data); n += 1
        if zone: open(str(p) + ':Zone.Identifier', 'w').write('[ZoneTransfer]\r\nZoneId=3\r\n')
    ext = ['hwp', 'pptx', 'pdf', 'png', 'jpg', 'mp4', 'zip', 'docx', 'xlsx', 'txt']
    for i in range(300):
        e, data = ext[i % 10], rnd.randbytes(rnd.choice([40, 900, 5000, 70000])) + str(i).encode()
        name = f'{"과제 수업 사진 영수증 안내".split()[i % 5]} {i:03}'
        put(down/f'{name}.{e}', data, i % 3 == 0)
        put(down/f'{name} (1).{e}', data, i % 2 == 0)
        if i < 100: put(down/f'{name} - 복사본.{e}', data)
        elif i < 200: put(down/f'모은 것/{i % 7}/{name}.{e}', data)
    for i in range(1000 - n): put(down/f'따로 {i:03}.{ext[i % 10]}', f'다른 내용 {i}'.encode()*3)
    return n
def first(f):
    until(lambda: f.seen(47), '첫 화면'); f.check(45, False); f.click(47); until(lambda: f.seen(52), '키'); f.click(52); until(lambda: f.seen(EDIT), '찾기')
def cards(f):
    if not f.seen(CARDS[0]): f.click(TAB)
    until(lambda: f.seen(CARDS[0]), '정리'); until(lambda: not any('세는 중' in f.text(c) for c in CARDS), '세기', 120)
def card(f, n): cards(f); f.click(CARDS[n]); until(lambda: f.seen(NLIST), '미리보기')
def files(d): return sum(1 for p in d.rglob('*') if p.is_file()) if d.exists() else 0
def done(f): until(lambda: f.seen(OKAY), '끝남', 120); return f.text(TITLE)

def big_test():
    S, D = ROOT/'lab/neat-pc', ROOT/'lab/neat-data'
    for p in (S, D): shutil.rmtree(p, ignore_errors=True)
    for n in ('바탕화면', '문서', '다운로드', '사진', '드라이브'): (S/n).mkdir(parents=True)
    down = S/'다운로드'; made = thousand(down); before = fact(S)
    ok('시험 파일 만들기', made == 1000 == sum(v is not None for v in before.values()), f'{made}개')
    vault = S/VAULT
    with Finder(D, S) as f:
        first(f); f.click(TAB); cards(f); print('   ', [f.text(c).replace('\n', ' ') for c in CARDS]); ok('보기만 해서는 그대로', fact(S) == before)
        card(f, 0); will = f.text(WILL); print('   ', will); ok('미리 본 수', will.startswith('500개'), will)
        f.click(GO); until(lambda: files(vault) >= 150, '절반쯤'); f.kill()
    n = files(vault); ok('치우다가 강제로 끔', 0 < n < 500, f'{n}개 옮겨진 때'); ok('끈 순간에도 잃은 파일 없음', sum(v is not None for v in fact(S).values()) == 1000)
    with Finder(D, S) as f:
        until(lambda: f.seen(RESUME), '이어서'); say = f.text(LEAD).replace('\n', ' '); print('   ', f.text(TITLE), '/', say)
        ok('다음에 켤 때 알림', say.startswith('500개 중') and f'{n}개까지' in say, say); f.snap(ROOT/'lab/home/stuck.png')
        f.click(RESUME); t = done(f); ok('이어서 끝냄', files(vault) == 500, t); f.snap(ROOT/'lab/home/done.png')
        gone = fact(S); kept = {v[0] for k, v in gone.items() if v and not k.startswith(VAULT)}
        ok('내용마다 하나는 남음', kept == {v[0] for v in before.values() if v})
        f.click(OKAY); card(f, 1); will = f.text(WILL); print('   ', will); m = int(will.split('개')[0].replace(',', '')); ok('나머지를 종류별로', m == 500, will)
        rooms = lambda: sum(files(down/r) for r in ('문서', '그림', '영상', '묶음과 설치 파일'))
        f.click(GO); until(lambda: rooms() >= 150, '절반쯤'); f.kill()
    n = rooms(); ok('나누다가 강제로 끔', 0 < n < 500, f'{n}개'); 
    with Finder(D, S) as f:
        until(lambda: f.seen(RESUME), '이어서'); f.click(RESUME); t = done(f); ok('이어서 나눔', rooms() == 500, t)
        f.click(UNDO); until(lambda: rooms() <= 350, '되돌리는 중'); f.kill()
    n = rooms(); ok('되돌리다가 강제로 끔', 0 < n < 500, f'{n}개 남은 때')
    with Finder(D, S) as f:
        until(lambda: f.seen(RESUME), '이어서 되돌리기'); print('   ', f.text(LEAD).replace('\n', ' '), '/', f.text(RESUME)); f.click(RESUME); print('   ', done(f))
        ok('종류별로 나누기 되돌림', fact(S) == gone)
        f.click(PAST); until(lambda: f.seen(NLIST), '지난 정리'); rows = f.rows(5, NLIST); print('   ', rows); f.snap(ROOT/'lab/home/past.png')
        ok('지난 기록이 실제와 같음', rows[0].endswith(', 500개를 되돌렸어요'), rows[0])
        k = next(i for i, r in enumerate(rows) if '보관함에 500개' in r); pick(f, k); until(lambda: u.IsWindowEnabled(f.ctl(UNDO)), '버튼'); f.click(UNDO); print('   ', done(f)); f.quit(30)
    after = fact(S); lost = [k for k in before if before[k] != after.get(k)]; extra = [k for k in after if k not in before]
    ok('1,000개 모두 처음과 같음 (경로, SHA-256, 수정 시각, 받은 표시, 폴더)', not lost and not extra, f'다른 것 {len(lost)}, 새로 생긴 것 {len(extra)} {lost[:3]} {extra[:3]}')
    (ROOT/'lab/neat-compare.json').write_text(__import__('json').dumps({'전': len(before), '후': len(after), '다름': lost, '더': extra}, ensure_ascii=False), encoding='utf8')
def pick(f, n):
    """목록 컨트롤의 한 줄을 고른다."""
    ph = P(int(f.p._handle)); m = k.VirtualAllocEx(ph, None, 4096, 0x3000, 4); item = struct.pack('<IiiIIIQiiqiiIIQQi4x', 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
    k.WriteProcessMemory(ph, m, item, len(item), None); u.SendMessageW(f.ctl(NLIST), 0x102b, n, m); k.VirtualFreeEx(ph, m, 0, 0x8000)

def small_test():
    S, D = ROOT/'lab/neat2-pc', ROOT/'lab/neat2-data'
    for p in (S, D): shutil.rmtree(p, ignore_errors=True)
    desk(S); down = S/'다운로드'
    for n, d in {'과제.hwp': '가', '과제(1).hwp': '가', '과제(2).hwp': '가', '보고서.pdf': '나', '설치.exe': '다', '윈도우.iso': '라', '새설치.msi': '마'}.items(): (down/n).write_text(d*9, encoding='utf8')
    for n in ('설치.exe', '윈도우.iso'): old(down/n)
    shutil.copy(down/'보고서.pdf', S/'문서/보고서 원본.pdf')
    for n in ('프로젝트', '프로젝트/.git'): (down/n).mkdir()
    (down/'프로젝트/과제.hwp').write_text('가'*9, encoding='utf8')
    with open(down/'아주 큰 영상.mp4', 'wb') as b: subprocess.run(['fsutil', 'sparse', 'setflag', str(down/'아주 큰 영상.mp4')], capture_output=True); b.truncate(3 << 30)
    before = fact_small(S)
    with Finder(D, S) as f:
        first(f); f.click(TAB); cards(f); print('   ', f.text(HEAD), '/', f.text(LINE).replace('\n', ' ')); print('   ', [f.text(c).replace('\n', ' ') for c in CARDS]); f.snap(ROOT/'lab/home/neat.png')
        ok('.git이 든 폴더는 건너뜀', '1개는 건드리지' in f.text(LINE))
        card(f, 3); ok('큰 파일은 보기만', f.rows(3, NLIST)[0].startswith('아주 큰 영상.mp4, 3.0 GB') and not f.seen(GO), f.rows(3, NLIST)[0]); f.click(BACK)
        card(f, 2); rows = f.rows(5, NLIST); print('   ', rows); ok('설치 파일은 처음에 골라져 있지 않음', len(rows) == 2 and all(r.startswith('뺌') for r in rows) and any('가상 PC' in r for r in rows)); f.snap(ROOT/'lab/home/setup.png')
        f.click(GO); time.sleep(.3); ok('아무것도 안 고르면 옮기지 않음', fact_small(S) == before); f.click(BACK)
        card(f, 0); rows = f.rows(9, NLIST); [print('   ', r) for r in rows]; f.snap(ROOT/'lab/home/same.png')
        ok('밖에 있는 것을 남김', any(r.startswith('고름, 보고서.pdf') and '보고서 원본.pdf' in r and '정리할 폴더 밖' in r for r in rows))
        n = next(i for i, r in enumerate(rows) if '과제(2)' in r); pick(f, n); f.key(0x20, NLIST); until(lambda: f.rows(9, NLIST)[n].startswith('뺌'), '하나 빼기')
        (down/'과제(1).hwp').write_text('그사이 바뀜', encoding='utf8'); f.click(GO); t = done(f); lead = f.text(LEAD); print('   ', t, '/', lead)
        ok('뺀 것과 바뀐 것은 그대로', (down/'과제(2).hwp').exists() and (down/'과제(1).hwp').read_text(encoding='utf8') == '그사이 바뀜' and '바뀌어서' in lead)
        ok('보고서는 보관함으로', not (down/'보고서.pdf').exists() and files(S/VAULT) >= 1)
        (down/'보고서.pdf').write_text('나중에 생긴 것', encoding='utf8'); f.click(UNDO); time.sleep(.2); print('   ', done(f), '/', f.text(LEAD)); ok('자리에 다른 파일이 있으면 덮어쓰지 않음', (down/'보고서.pdf').read_text(encoding='utf8') == '나중에 생긴 것' and files(S/VAULT) >= 1)
        f.quit(30)
def bin_test():
    """보관함을 비우면 Windows 휴지통으로만 간다. 끝나면 보낸 것을 모두 되찾는다."""
    S, D = ROOT/'lab/neat3-pc', ROOT/'lab/neat3-data'
    for p in (S, D): shutil.rmtree(p, ignore_errors=True)
    for n in ('바탕화면', '문서', '다운로드', '사진', '드라이브'): (S/n).mkdir(parents=True)
    down = S/'다운로드'
    for i in range(5): (down/f'안내 {i}.txt').write_text(f'안내 {i}', encoding='utf8'); (down/f'안내 {i} (1).txt').write_text(f'안내 {i}', encoding='utf8')
    with Finder(D, S) as f:
        first(f); f.click(TAB); card(f, 0); f.click(GO); print('   ', done(f), '/', f.text(LEAD)); ok('공간은 아직 그대로라고 말함', '보관함을 비워' in f.text(LEAD))
        sent = {p.name: p.read_bytes() for p in (S/VAULT).rglob('*') if p.is_file()}; f.click(PAST); until(lambda: f.seen(NLIST), '지난 정리'); pick(f, 0)
        until(lambda: u.IsWindowEnabled(f.ctl(EMPTY)), '버튼'); u.PostMessageW(f.ctl(EMPTY), 0xf5, 0, 0); answer(f, 0); time.sleep(.3); ok('그대로 두기를 고르면 그대로', files(S/VAULT) == 5)
        u.PostMessageW(f.ctl(EMPTY), 0xf5, 0, 0); answer(f, 1); until(lambda: f.seen(OKAY) and '휴지통' in f.text(TITLE), '비움', 60); t = f.text(TITLE); print('   ', t, '/', f.text(LEAD)); ok('휴지통으로 보냄', t.startswith('5개를 휴지통으로') and files(S/VAULT) == 0)
        f.quit(30)
    out = trash.back(S); got = {p.name: p.read_bytes() for p in (S/VAULT).rglob('*') if p.is_file()} if (S/VAULT).exists() else {}
    ok('휴지통에서 5개를 모두 되찾음', got == sent and len(got) == 5, out[-2] if len(out) > 1 else out)
def words_test():
    """못 옮기는 것을 없다고 하지 않고, 정리가 끝나도 치던 글을 건드리지 않는다."""
    S, D = ROOT/'lab/neat4-pc', ROOT/'lab/neat4-data'
    for p in (S, D): shutil.rmtree(p, ignore_errors=True)
    for n in ('바탕화면', '문서', '다운로드', '사진', '드라이브'): (S/n).mkdir(parents=True)
    down = S/'다운로드'
    for n in ('과제.hwp', '과제(1).hwp'): (down/n).write_text('같은 과제', encoding='utf8')
    h = k.CreateFileW(str(down/'과제(1).hwp'), 0x40000000, 0, None, 3, 0, None)
    with Finder(D, S) as f:
        first(f); f.click(TAB); cards(f); t = f.text(CARDS[0]).replace('\n', ' '); ok('열려 있어 못 옮기는 것을 없다고 하지 않음', '옮길 수 있는 것이 없어요' in t, t)
        f.click(CARDS[0]); until(lambda: f.seen(NLIST) or '뺀 파일' in f.text(LINE), '이유'); ok('이유를 보여 줌', '다른 프로그램이 열어' in f.text(LINE), f.text(LINE).replace('\n', ' ')); k.CloseHandle(P(h)); f.click(BACK)
        for i in range(400): (down/f'묶음 {i}.zip').write_bytes(b'z'*(i+1))
        cards(f); f.click(TAB); f.click(BACK) if f.seen(BACK) else None; f.click(30); f.click(TAB); time.sleep(.5); card(f, 1); f.click(GO); until(lambda: files(down/'묶음과 설치 파일') > 20, '옮기는 중'); f.click(30); until(lambda: f.seen(EDIT), '찾기'); f.type('묶음 12')
        until(lambda: files(down/'묶음과 설치 파일') >= 400, '끝', 120); time.sleep(.8); a = C.c_uint(); b = C.c_uint(); r = u.SendMessageW(f.ctl(EDIT), 0xb0, 0, 0); ok('정리가 끝나도 치던 글이 그대로', f.text(EDIT) == '묶음 12' and (r & 0xffff) == (r >> 16 & 0xffff) and f.seen(EDIT), f'선택 {r & 0xffff}~{r >> 16 & 0xffff}')
        f.click(TAB); until(lambda: f.seen(OKAY), '결과'); ok('결과는 정리 탭에 남음', f.text(TITLE).endswith('나눴어요'), f.text(TITLE)); f.quit(30)
def fact_small(r): return {str(p.relative_to(r)): (p.stat().st_size, p.stat().st_mtime_ns) for p in r.rglob('*') if p.is_file()}
def old(p):
    """만든 날과 바뀐 날을 120일 전으로."""
    os.utime(p, (OLD, OLD)); h = k.CreateFileW(str(p), 0x100, 7, None, 3, 0, None); t = int((OLD + 11644473600)*10**7); ft = W.FILETIME(t & 0xffffffff, t >> 32); k.SetFileTime(P(h), C.byref(ft), None, C.byref(ft)); k.CloseHandle(P(h))
k.CreateFileW.restype = P
if __name__ == '__main__':
    for t in [big_test, small_test, bin_test, words_test] if len(sys.argv) < 2 else [globals()[a] for a in sys.argv[1:]]: t()
    print(sum(results), '통과', len(results)-sum(results), '실패'); sys.exit(not all(results))
