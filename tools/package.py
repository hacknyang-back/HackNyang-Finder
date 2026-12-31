"""배포 목록을 한정하고 새 디렉터리에서 무결성을 검증한다."""
from pathlib import Path
import hashlib,subprocess,tempfile,zipfile,shutil,sys
p=Path
out=p('dist')
out.mkdir(exist_ok=True)
exe='HackNyangFinder.exe'
archive='HackNyangFinder-0.1.0-preview.1-windows-x64.zip'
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
with zipfile.ZipFile(out/archive,'w',zipfile.ZIP_DEFLATED,compresslevel=9) as z:
    for n in [exe]+names:z.write(out/n,n)
    z.writestr('SHA256SUMS.txt',line(src,exe))
s=line(src,exe)+line(out/archive,archive)
if (out/'A'/exe).is_file():s+=line(out/'A'/exe,'A/'+exe)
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

