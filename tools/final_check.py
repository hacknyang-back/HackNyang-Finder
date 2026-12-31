"""한 번에 하나의 시험만 실행하고 입력 및 측정 대상을 분리한다."""
import hashlib,os,subprocess,tempfile,sys,zipfile
from pathlib import Path
def invoke(script,params,name,stage):
    env=dict(os.environ,PYTHONUTF8='1',FINDER_EVIDENCE=stage+'/',FINDER_STAGE=name.split('-')[-1])
    data=subprocess.check_output([sys.executable,'tools/'+script+'.py',*params],env=env,timeout=240)
    text=data.decode().replace('\r','')
    (Path('evidence')/stage/(name+'.txt')).write_text(text,encoding='utf8')
    print(text,flush=True)
def extract(root):
    d=Path(tempfile.mkdtemp(dir='lab')).resolve()
    zipfile_path=next(root.glob('*'+versions[root.name]+'*.zip'))
    with zipfile.ZipFile(zipfile_path) as z:
        assert z.testzip() is None and set(z.namelist())=={'HackNyangFinder.exe','LICENSE','NOTICE.txt','Rust-COPYRIGHT-library.html','시작하기.md','SHA256SUMS.txt'}
        z.extractall(d)
    file=d/'HackNyangFinder.exe'
    if root.name=='dist':
        binary=file.read_bytes().lower()
        assert b'mfplat.dll' not in binary and b'mfreadwrite.dll' not in binary
    assert file.read_bytes()==(root/file.name).read_bytes()
    assert hashlib.sha256(file.read_bytes()).hexdigest()==(d/'SHA256SUMS.txt').read_text().split()[0]
    return file
versions={'C':'0.2.0-preview.1','C2':'0.2.0-preview.2','dist':'0.3.0-preview.1'}
d=extract(Path('dist'))
if '--performance' in sys.argv:
    import ctypes as ct
    def ticks():
        counters=[ct.c_uint64() for _ in range(3)]
        assert ct.windll.kernel32.GetSystemTimes(*(ct.byref(n) for n in counters))
        return [n.value for n in counters]
    start=ticks()
    invoke('gui',[d],'window','D')
    for stage in ['C','C2','D']:
        exe=extract(Path('dist')/stage) if stage!='D' else d
        invoke('real_files',[exe],'real-'+stage,'D')
    idle,kernel,user=[b-a for a,b in zip(start,ticks())]
    Path('evidence/D/load.txt').write_text(f'창과 실제 파일 검사 구간 시스템 전체 평균 CPU {100*(1-idle/(kernel+user)):.2f}% (검색냥과 측정 도구 포함)\n',encoding='utf8')
    invoke('build',['--bench'],'memory','D')
else:
    invoke('parser_checks',[d],'parser','D')
    invoke('documents',[d,Path('lab/hwp-case').read_text().strip()],'documents','D')
    subprocess.run(['cmd.exe','/d','/c',r'tools\codec.cmd','test'],check=True)
    invoke('music',[d],'music','D')
