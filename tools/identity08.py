"""실제 별도 드라이브를 연결하지 않고 같은 경로의 다른 NTFS 폴더를 시험한다."""
import os
import tempfile
from pathlib import Path
from drawer08 import command, confirm, g, select, snapshot, start, status, close


def switch(path, new, lab):
    # 방금 만든 시험 폴더만 같은 전용 영역 안에서 교체한다.
    assert path.resolve().parent == new.resolve().parent == lab
    assert lab.parent == Path('lab').resolve() and lab.name.startswith('identity-')
    assert path.is_dir() and not path.is_junction() and not new.exists()
    path.rename(new)
    path.mkdir()
    assert path.stat().st_ino != new.stat().st_ino


def test(app):
    lab = Path(tempfile.mkdtemp(prefix='identity-', dir='lab')).resolve()
    src, out = lab/'원본', lab/'출력'
    src.mkdir()
    out.mkdir()
    name = '수업.txt'
    (src/name).write_bytes(b'123')
    before = snapshot(src)
    start(app)
    try:
        g.put(2, src)
        command(4)
        status('완료', 1)
        select()
        command(132)
        status('총 1개')
        command(131)
        status('재확인 0개', 1)
        g.put(2, out)
        command(146)
        status('해결할 항목 0')
        switch(out, lab/'처음 출력', lab)
        (out/name).write_bytes(b'kept')
        target = snapshot(out)
        confirm(149)
        status('대상 변경')
        assert snapshot(out)==target and not list((lab/'처음 출력').iterdir())
        print('승인 직전 목적지 교체 차단 · 기존 파일과 첫 목적지 변화 0')
        command(146)
        status('해결할 항목 0')
        confirm(149)
        status('내용 대조 완료')
        edition, = [p for p in out.iterdir() if p.is_dir()]
        assert (edition/'자료01'/name).read_bytes()==b'123'
        assert (out/name).read_bytes()==b'kept'
        assert snapshot(src)==before
        command(17)
        status('취소했습니다', 0)
        switch(src, lab/'처음 원본', lab)
        (src/name).write_bytes(b'456')
        t=before[Path(name)][0]
        os.utime(src/name,ns=(t,t))
        changed=snapshot(src)
        command(15)
        status('다른 위치', 0)
        assert snapshot(src)==changed and snapshot(lab/'처음 원본')==before
        print('같은 경로·파일명·길이·수정 시각의 다른 루트 차단 · 자동 승계 0')
    finally:
        close()


if __name__=='__main__':
    test(Path('target/release/HackNyangFinder.exe').resolve())
