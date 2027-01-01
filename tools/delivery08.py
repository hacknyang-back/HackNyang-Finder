"""직접 빌드한 ZIP 또는 그와 바이트가 같은 공개 ZIP을 풀어 두 번째 수업 사본만 다시 읽는다."""
from pathlib import Path
import sys, tempfile, zipfile, hashlib, tomllib, ctypes as C
from product08 import run
from drawer08 import command, select, status, start, close, snapshot, g, search


def check():
    version = tomllib.loads(Path('Cargo.toml').read_text(encoding='utf-8-sig'))['package']['version']
    folder = Path('dist/Release')
    if '--download' in sys.argv:
        folder = Path('lab/download')
    archive = folder/f'HackNyang-Finder-v{version}-Windows-x64.zip'
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    assert (folder/'SHA256SUMS.txt').read_text().strip()==digest+'  '+archive.name
    if '--download' in sys.argv:
        for item in (archive,folder/'SHA256SUMS.txt'):
            assert item.read_bytes()==(Path('dist/Release')/item.name).read_bytes()
    stage = Path(tempfile.mkdtemp(prefix='unpack-',dir='lab')).resolve()
    names={'HackNyangFinder.exe','SHA256SUMS.txt','시작하기.md','NOTICE.txt','Rust-COPYRIGHT-library.html','LICENSE'}
    with zipfile.ZipFile(archive) as z:
        assert z.testzip() is None and len(z.namelist())==6 and set(z.namelist())==names
        z.extractall(stage)
    exe=stage/'HackNyangFinder.exe'
    data=exe.read_bytes()
    assert data==Path('target/release/HackNyangFinder.exe').read_bytes()
    assert hashlib.sha256(data).hexdigest()==(stage/'SHA256SUMS.txt').read_text().split()[0]
    assert all(version in (stage/f).read_text(encoding='utf8') for f in ['시작하기.md','NOTICE.txt'])
    lesson=run(exe)
    before=snapshot(lesson)
    start(exe)
    try:
        caption=C.create_unicode_buffer(256)
        g.u.GetWindowTextW(g.h,caption,len(caption))
        assert version in caption.value
        print(caption.value,'zip',digest,flush=True)
        g.put(2,lesson)
        command(4)
        status('완료',4)
        search('ext:html',1)
        select()
        command(97)
        status('확인됨 2')
        assert '찾지 못함 0' in g.get(7)
        command(89)
        status('완료',1)
        search('ext:png',1)
        command(95)
        status('축소 해독 1/1')
        print('새 창에서 2판만 검사 · 직접 참조 2개와 실제 PNG 해독 확인')
    finally:
        close()
        assert before==snapshot(lesson)


if __name__=='__main__':
    check()
