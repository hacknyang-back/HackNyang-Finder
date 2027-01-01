"""이름과 내용의 독립 비교, 규칙 재적용과 합성 표식 검증."""
import os, tempfile, uuid, zipfile
from pathlib import Path
from collections08 import select, expect, snapshot, close, launch, g

def run(exe):
    folder=Path(tempfile.mkdtemp(dir='lab')).resolve()
    docs=folder/'실습 묶음'
    other=folder/'이전'
    tmp=folder/'tmp'
    for path in [docs,other,tmp]:
        path.mkdir()
    marker='SYNTHETIC-'+uuid.uuid4().hex
    title='도커 교육 실습.txt'
    raw=(marker+'\ndocker run -p 8080:80\n10.24.0.8/24\n설치와 실행').encode()
    (docs/title).write_bytes(raw)
    (docs/'강의 자료.txt').write_bytes(raw)
    (other/title).write_text('별개 단원\nWindows\n장치 드라이버 설치',encoding='utf8')
    before=snapshot(folder)
    env=os.environ.copy()
    os.environ.update(TEMP=str(tmp),TMP=str(tmp))
    launch(exe)
    try:
        g.put(2,folder)
        g.click(4)
        g.wait(lambda:g.count()==3 and '완료' in g.get(7))
        g.click(63)
        for term,label in [('path:"실습 묶음"','내용 완전 일치'),('ㄷㅋ "도커 교육" -백업 ext:txt 수정일:최근30일','본문 차이')]:
            g.put(1,term)
            expect('결과 2개',2)
            g.click(49)
            g.wait(lambda:label in g.get(7))
            print('F17',label)
            g.click(89)
            expect('결과 2개',2)
        g.put(64,'실습 자동')
        g.click(67)
        expect('실습 자동',2)
        g.click(15)
        g.wait(lambda:g.count()==3 and '완료' in g.get(7))
        g.click(68)
        expect('실습 자동',2)
        print('F09 · 복합 조건 저장 전후 2건')
        g.put(1,'')
        g.click(85)
        g.wait(lambda:g.count()==3 and '모아 보기' in g.get(7))
        g.u.SendMessageW(g.h,273,96,0)
        g.wait(lambda:'관련 후보 1쌍' in g.get(7))
        print('F17 · 관련 없는 문서 1건과 연결 0')
        g.put(1,'본문:'+marker)
        g.wait(lambda:g.count()==2 and '이번 본문 색인' in g.get(7))
        g.u.SendMessageW(g.h,273,115,0)
        g.wait(lambda:g.count()==0 and not g.get(1) and not g.get(8) and not g.get(9))
        assert g.u.SendMessageW(g.ctl(65),326,0,0)==0
        print('F04 · 이 창의 기억 해제')
    finally:
        close()
        for var in ['TEMP','TMP']:
            if var in env:
                os.environ[var]=env[var]
            else:
                os.environ.pop(var,None)
    assert snapshot(folder)==before and not list(tmp.iterdir())
    package,=list(Path('dist/Release').glob('*.zip'))
    with zipfile.ZipFile(package) as z:
        assert len(z.namelist())==6
        for file in z.namelist():
            data=z.read(file)
            for token in [marker,str(folder),str(Path.cwd())]:
                assert all(token.encode(e) not in data for e in ('utf8','utf-16le'))
    print('F35 · 합성 폴더 변동 0 · 전용 임시 폴더 잔류 0 · 패키지 6개 표식 및 작업 경로 없음')

if __name__=='__main__':
    run(Path('target/release/HackNyangFinder.exe').resolve())
