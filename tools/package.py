"""배포 목록을 한정하고 새 디렉터리에서 무결성을 검증한다."""
from pathlib import Path
import hashlib,subprocess,tempfile,zipfile,shutil,sys
p=Path
import tomllib
version=tomllib.loads(p('Cargo.toml').read_text())['package']['version']
out=p('dist/B2') if version=='0.1.0-preview.2' else p('dist/C2') if version=='0.2.0-preview.2' else p('dist')
if '--without-video' in sys.argv:out=p('dist/NoVideo')
out.mkdir(parents=True,exist_ok=True)
exe='HackNyangFinder.exe'
archive=f'HackNyangFinder-{version}-windows-x64.zip'
if '--without-video' in sys.argv:archive=archive.replace('.zip','-no-video.zip')
def digest(f):return hashlib.sha256(f.read_bytes()).hexdigest()
def line(f,name):return f'{digest(f)}  {name}\n'
src=p('target/release')/exe
blob=src.read_bytes()
for name in ('\\Users\\','vault-','active.lock','safe/master.txt','HackNyang_Finder_Master_Prompt','FINDER_TEST_INTERRUPT'):
    for enc in ('utf8','utf-16le'):
        assert name.lower().encode(enc) not in blob.lower()
shutil.copyfile(src,out/exe)
lib=p(subprocess.check_output(['rustc','--print','sysroot'],text=True).strip())/'share/doc/rust/COPYRIGHT-library.html'
names=['LICENSE','NOTICE.txt','시작하기.md','Rust-COPYRIGHT-library.html']
for f,n in zip([p('LICENSE'),p('NOTICE.txt'),p('START.md'),lib],names):
    shutil.copyfile(f,out/n)
if '--without-video' in sys.argv:
    guide=out/'시작하기.md'
    content=guide.read_text(encoding='utf8').replace('-windows-x64.zip','-windows-x64-no-video.zip')
    guide.write_text(content.replace('Windows x64 · 읽기 전용','Windows x64 · 영상 제외판 · 읽기 전용'),encoding='utf8')
with zipfile.ZipFile(out/archive,'w',zipfile.ZIP_DEFLATED,compresslevel=9) as z:
    for n in [exe]+names:z.write(out/n,n)
    z.writestr('SHA256SUMS.txt',line(src,exe))
s=line(src,exe)+line(out/archive,archive)
for stage in ('A','B2'):
    if (out/stage/exe).is_file():s+=line(out/stage/exe,stage+'/'+exe)
(out/'SHA256SUMS.txt').write_text(s,encoding='ascii')
print(s,src.stat().st_size,(out/archive).stat().st_size)
with zipfile.ZipFile(out/archive) as z:
    assert z.testzip() is None
    assert set(z.namelist())==set(names+[exe,'SHA256SUMS.txt'])
    dst=p(tempfile.mkdtemp(dir='lab'))
    z.extractall(dst)
assert digest(dst/exe)==digest(src)
if '--gui' in sys.argv:
    subprocess.run([sys.executable,'tools/gui.py',str((dst/exe).absolute())],check=True)

