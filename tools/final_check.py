"""한 번에 하나의 시험만 실행하고 입력 및 측정 대상을 분리한다."""
import hashlib,os,subprocess,tempfile,sys,zipfile
from pathlib import Path
def invoke(script,params,name,stage):
    env=dict(os.environ,PYTHONUTF8='1',FINDER_EVIDENCE=stage+'/')
    data=subprocess.check_output([sys.executable,'tools/'+script+'.py',*params],env=env,timeout=240)
    text=data.decode().replace('\r','')
    (Path('evidence')/stage/(name+'.txt')).write_text(text,encoding='utf8')
    print(text,flush=True)
def extract(root):
    d=Path(tempfile.mkdtemp(dir='lab')).resolve()
    zipfile_path=next(root.glob('*'+('0.2.0-preview.1' if root==Path('dist') else '0.1.0-preview.2')+'*.zip'))
    with zipfile.ZipFile(zipfile_path) as z:
        assert z.testzip() is None and set(z.namelist())=={'HackNyangFinder.exe','LICENSE','NOTICE.txt','Rust-COPYRIGHT-library.html','시작하기.md','SHA256SUMS.txt'}
        z.extractall(d)
    file=d/'HackNyangFinder.exe'
    assert file.read_bytes()==(root/file.name).read_bytes()
    assert hashlib.sha256(file.read_bytes()).hexdigest()==(d/'SHA256SUMS.txt').read_text().split()[0]
    return file
b=extract(Path('dist/B2'))
c=extract(Path('dist'))
if '--performance' in sys.argv:
    invoke('gui',[b],'window','B2')
    invoke('gui',[c],'window','C')
    invoke('real_files',[b,c],'real-files','C')
    invoke('build',['--bench'],'memory','C')
else:
    invoke('parser_checks',[c],'parser','C')
    invoke('documents',[c,Path('lab/hwp-case').read_text().strip()],'documents','C')

