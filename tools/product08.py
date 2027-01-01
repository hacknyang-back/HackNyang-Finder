"""서랍을 재사용한 두 번째 수업과 실제 한글 경로, 사본 검수. 시험용 창에서만 동작한다."""
from pathlib import Path
import os, tempfile, sys
from html.parser import HTMLParser
from drawer_more08 import blur
from drawer08 import g, command, start, close, confirm, status, select, search, snapshot, row


class Lesson(HTMLParser):
    def __init__(self):
        super().__init__()
        self.refs = []
    def handle_starttag(self, tag, attrs):
        if tag in ['img', 'a']:
            self.refs.append(dict(attrs)['src' if tag == 'img' else 'href'])


def run(exe):
    base = Path(tempfile.mkdtemp(prefix='product-', dir='lab')).resolve()
    base=Path('\\\\?\\'+str(base))
    src, out = base/'원본', base/'학생에게'
    out.mkdir()
    rel = Path('공개 수업') / ('긴한글경로' * 16) / ('명령어실습' * 23)
    folder = src / rel
    (folder/'common').mkdir(parents=True)
    html = '<!doctype html><meta charset="utf-8"><title>수업</title><p>파일 권한</p><img src="common/그림.png"><a href="실습.md">따라하기</a>'
    (folder/'시작.html').write_bytes(html.encode())
    image = blur(0)
    (folder/'common/그림.png').write_bytes(image)
    (folder/'실습.md').write_bytes('# 한글 실습'.encode())
    old, new = src/'과제.txt', src/'연습문제.txt'
    old.write_bytes(b'123')
    (src/'해설.txt').write_bytes(b'exclude')
    before = snapshot(src)
    assert len(str(folder/'시작.html')) > 260
    print('경로 길이',len(str(folder/'시작.html')))
    os.environ['FINDER_EVIDENCE_ROOT']='lab/results/08'
    start(exe)
    try:
        g.put(2,src)
        command(4)
        status('완료',5)
        search('과제',1)
        select()
        command(175)
        status('즐겨찾기에 추가')
        command(177)
        status('완료',1)
        assert g.get(1)=='태그:즐겨찾기'
        select()
        command(176)
        status('완료',0)
        search('-해설',4)
        command(133)
        status('4개 담음')
        command(131)
        status('재확인 0개',4)
        command(169)
        g.wait(lambda:'★' in g.get(9))
        g.put(168,'다른 수업')
        command(134)
        status('다른 수업',0)
        command(200)
        status('첫 서랍',4)
        g.put(2,out)
        command(146)
        status('해결할 항목 0')
        command(174)
        status('학생용 최종 검수',4)
        assert '메타데이터' in row('그림.png')
        assert not list(out.iterdir())
        command(160)
        status('해결할 항목 0')
        confirm(149)
        status('내용 대조 완료')
        first,=out.iterdir()
        first_before=snapshot(first)
        lesson=first/'자료01'/rel
        parsed=Lesson()
        parsed.feed((lesson/'시작.html').read_text(encoding='utf8'))
        assert parsed.refs==['common/그림.png','실습.md']
        assert (lesson/parsed.refs[0]).read_bytes()==image
        assert (lesson/parsed.refs[1]).read_text(encoding='utf8')=='# 한글 실습'
        assert len(first_before)==4 and before==snapshot(src)
        print('한글 HTML 참조 2개·그림과 본문 확인',flush=True)
        old.rename(new)
        before=snapshot(src)
        command(15)
        status('완료')
        command(131)
        status('재확인 1개',4)
        row('과제.txt')
        command(170)
        g.wait(lambda:'다시 연결' in g.get(119))
        search('연습문제',1)
        select()
        confirm(171)
        status('재확인 0개',4)
        assert '직접 다시 연결' in row('연습문제')
        command(146)
        status('해결할 항목 0')
        assert '이름·위치 변경 후보' in row('과제.txt')
        confirm(149)
        status('내용 대조 완료')
        second,=[p for p in out.iterdir() if p!=first]
        assert (second/'자료01/연습문제.txt').read_bytes()==b'123'
        assert snapshot(first)==first_before
        g.put(168,'1')
        command(172)
        status('1판과 현재 서랍 비교')
        assert '이름·위치 변경 후보' in row('과제.txt')
        confirm(173)
        status('사본 재검수 일치')
        p=first/'자료01/과제.txt'
        st=p.stat()
        p.write_bytes(b'abc')
        os.utime(p,ns=(st.st_atime_ns,st.st_mtime_ns))
        confirm(173)
        status('재검수 중단')
        assert '과제.txt' in g.get(7) and p.read_bytes()==b'abc'
        g.put(168,'2')
        confirm(173)
        status('사본 재검수 일치')
        assert snapshot(src)==before
        print('즐겨찾기·재연결·두 판 대조·변조 검출 통과, 원본 변화 0')
        print('실제 DPI',g.u.GetDpiForWindow(g.h))
        g.snap('product-history',False)
        return second
    finally:
        close()
        assert snapshot(src)==before


if __name__=='__main__':
    run(Path(sys.argv[1] if len(sys.argv)>1 else 'target/release/HackNyangFinder.exe').resolve())
