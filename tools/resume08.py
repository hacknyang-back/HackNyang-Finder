"""새 시험 폴더 안에서 사본 중단, 재개와 기존 대상 편집을 검사한다."""
from pathlib import Path
import tempfile, time, os
from drawer08 import g, snapshot, status, start, close, command, confirm

def test(tamper):
    lab=Path(tempfile.mkdtemp(dir="lab")).resolve()
    src=lab/'원본'
    out=lab/'대상'
    src.mkdir()
    out.mkdir()
    for i in range(8):
        (src/f'{i}.bin').write_bytes(bytes([i])*(2**20))
    before=snapshot(src)
    start(Path("target/release/HackNyangFinder.exe").resolve())
    try:
        g.put(2,src)
        command(4)
        status('완료',8)
        command(133)
        status('8개 담음')
        command(131)
        status('재확인 0개',8)
        g.put(2,out)
        command(147)
        status('해결할 항목 0')
        command(18)
        g.wait(lambda:'✓' in g.get(18))
        t=time.monotonic()
        confirm(149)
        file=g.wait(lambda:next(out.glob('준비중-*/*/*.bin'),None),20)
        g.wait(lambda:'복사·내용 대조' in g.get(7))
        print('취소 요청 당시 경과 초',time.monotonic()-t,g.get(7))
        command(17)
        status('중단 ·')
        assert len(list(out.iterdir()))==1
        partial=snapshot(file.parent)
        assert len(partial)<8
        assert all(before[k][-1]==v[-1] for k,v in partial.items())
        command(18)
        g.wait(lambda:'✓' not in g.get(18))
        if tamper:
            st=file.stat()
            file.write_bytes(b'X'*st.st_size)
            os.utime(file,ns=(st.st_atime_ns,st.st_mtime_ns))
            kept=snapshot(file.parent)
        t=time.monotonic()
        confirm(150)
        if tamper:
            status('대상 변경')
            assert snapshot(file.parent)==kept
            assert not list(out.glob('자료-*'))
        else:
            status('내용 대조 완료')
            assert f'재사용 {len(partial)*(2**20)} B' in g.get(7)
            print('검증 후 재개 초',time.monotonic()-t)
            result,=out.iterdir()
            assert result.name.startswith('자료-')
            assert {k:v[-1] for k,v in snapshot(result/'자료01').items()}=={k:v[-1] for k,v in before.items()}
    finally:
        close()
        assert snapshot(src)==before
    print('중단 후 대상 편집',tamper,'원본 변화 0')
if __name__=='__main__':
    test(False)
    test(True)
