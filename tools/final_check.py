"""한 번에 하나의 시험만 실행하고 입력 및 측정 대상을 분리한다."""
import hashlib,os,subprocess,tempfile,sys,zipfile,tomllib
from pathlib import Path
results=Path('lab/results')
results.mkdir(exist_ok=True,parents=True)
def invoke(script,params,name,stage):
    env=dict(os.environ,FINDER_EVIDENCE_ROOT=str(results),PYTHONUTF8='1',FINDER_EVIDENCE=stage+'/',FINDER_STAGE=name.split('-')[-1])
    data=subprocess.check_output([sys.executable,'tools/'+script+'.py',*params],env=env,timeout=240)
    text=data.decode().replace('\r','')
    (results/stage/(name+'.txt')).write_text(text,encoding='utf8')
    print(text,flush=True)
def extract(root):
    d=Path(tempfile.mkdtemp(dir='lab')).resolve()
    zipfile_path=root/f'HackNyang-Finder-v{version}-Windows-x64.zip'
    expected=hashlib.sha256(zipfile_path.read_bytes()).hexdigest()+'  '+zipfile_path.name
    assert (root/'SHA256SUMS.txt').read_text(encoding='ascii').strip()==expected
    with zipfile.ZipFile(zipfile_path) as z:
        assert z.testzip() is None and len(z.namelist())==6 and set(z.namelist())=={'HackNyangFinder.exe','LICENSE','NOTICE.txt','Rust-COPYRIGHT-library.html','시작하기.md','SHA256SUMS.txt'}
        z.extractall(d)
    file=d/'HackNyangFinder.exe'
    if root.name=='Release':
        binary=file.read_bytes().lower()
        assert b'mfplat.dll' not in binary and b'mfreadwrite.dll' not in binary
    assert hashlib.sha256(file.read_bytes()).hexdigest()==(d/'SHA256SUMS.txt').read_text().split()[0]
    return file
version=tomllib.loads(Path('Cargo.toml').read_text(encoding='utf-8-sig'))['package']['version']
d=extract(Path('dist/Release'))
(results/'E').mkdir(exist_ok=True)
if '--performance' in sys.argv:
    import ctypes as ct
    def ticks():
        counters=[ct.c_uint64() for _ in range(3)]
        assert ct.windll.kernel32.GetSystemTimes(*(ct.byref(n) for n in counters))
        return [n.value for n in counters]
    start=ticks()
    invoke('gui',[d],'window','E')
    invoke('real_files',[d],'real-E','E')
    idle,kernel,user=[b-a for a,b in zip(start,ticks())]
    (results/'E/load.txt').write_text(f'창과 실제 파일 검사 구간 시스템 전체 평균 CPU {100*(1-idle/(kernel+user)):.2f}% (검색냥과 측정 도구 포함)\n',encoding='utf8')
    invoke('build',['--bench'],'memory','E')
else:
    for mode in ['test','visual']:
        subprocess.run(['cmd.exe','/d','/c',r'tools\codec.cmd',mode],check=True)
    for app,stage in [(Path('lab/NoVideo/HackNyangFinder.exe').resolve(),'E/NoVideo'),(d,'E')]:
        (results/stage).mkdir(exist_ok=True,parents=True)
        invoke('parser_checks',[app],'parser',stage)
        invoke('documents',[app,Path('lab/hwp-case').read_text().strip()],'documents',stage)
        invoke('music',[app],'music',stage)
        invoke('visual',[app]+(['--without'] if app!=d else []),'visual',stage)
        if app!=d:invoke('gui',[app],'window',stage)
