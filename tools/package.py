"""공개 폴더에는 영상 포함판 ZIP과 이 ZIP 한 개의 검증값만 쓴다."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile

version = tomllib.loads(Path('Cargo.toml').read_text(encoding='utf-8-sig'))['package']['version']
name = 'HackNyangFinder.exe'
binary = Path('target/release') / name
blob = binary.read_bytes()
for needle in ('\\Users\\', '/Users/', 'vault-', 'active.lock', 'safe/master.txt',
               'HackNyang_Finder_Master_Prompt', 'FINDER_TEST_INTERRUPT'):
    for encoding in ('utf8', 'utf-16le'):
        if needle.lower().encode(encoding) in blob.lower():
            raise RuntimeError('배포 파일에 개인 경로나 시험용 문자열이 있습니다.')

Path('lab').mkdir(exist_ok=True)
if '--without-video' in sys.argv:
    # 영상 모듈 없이 동작하는지 확인하는 시험 전용 실행 파일.
    dst = Path('lab/NoVideo')
    dst.mkdir(exist_ok=True)
    shutil.copyfile(binary, dst / name)
    print('영상 제외 시험용 EXE', len(blob), 'B')
    sys.exit(0)

if '영상 비교가 빠진 빌드입니다.'.encode() in blob or 'video/mp4'.encode('utf-16le') not in blob:
    raise SystemExit('영상 포함판을 먼저 빌드하세요.')

out = Path('dist/Release')
out.mkdir(parents=True, exist_ok=True)
archive = out / f'HackNyang-Finder-v{version}-Windows-x64.zip'
checksum = out / 'SHA256SUMS.txt'
if set(out.iterdir()) - {archive, checksum}:
    raise SystemExit('공개 폴더에 다른 파일이 있습니다. 기존 파일은 변경하지 않았습니다.')
notice = Path('NOTICE.txt').read_bytes()
rust_version = subprocess.check_output(['rustc', '--version'], text=True).split()[1]
if f'Rust {rust_version} 표준 라이브러리'.encode() not in notice:
    raise SystemExit('Rust 버전이 바뀌었습니다. python tools/notices.py로 고지를 갱신하세요.')
sysroot = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip())
copyright_file = sysroot / 'share/doc/rust/COPYRIGHT-library.html'
exe_hash = hashlib.sha256(blob).hexdigest()
files = {
    name: blob,
    'LICENSE': Path('LICENSE').read_bytes(),
    'NOTICE.txt': notice,
    '시작하기.md': Path('START.md').read_bytes(),
    'Rust-COPYRIGHT-library.html': copyright_file.read_bytes(),
    'SHA256SUMS.txt': f'{exe_hash}  {name}\n'.encode('ascii'),
}
# 입력 파일 경로, 로컬 시간, 권한, 불필요한 추가 필드를 ZIP에 남기지 않는다.
with tempfile.TemporaryDirectory(dir='lab') as work:
    candidate = Path(work) / archive.name
    with zipfile.ZipFile(candidate, 'w') as z:
        for filename, data in files.items():
            entry = zipfile.ZipInfo(filename)
            entry.create_system = 0
            z.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    with zipfile.ZipFile(candidate) as z:
        assert z.testzip() is None and z.namelist() == list(files)
        assert all(z.read(k) == v for k, v in files.items())
    shutil.copyfile(candidate, archive)
digest = hashlib.sha256(archive.read_bytes()).hexdigest()
checksum.write_bytes(f'{digest}  {archive.name}\n'.encode('ascii'))
print(name, exe_hash, len(blob), 'B')
print(archive.name, digest, archive.stat().st_size, 'B')
if '--gui' in sys.argv:
    subprocess.run([sys.executable, 'tools/final_check.py', '--performance'], check=True)
