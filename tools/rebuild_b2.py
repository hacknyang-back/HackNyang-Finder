"""공통 검색 코드의 수정 사항을 문서 기능 이전 B2에도 적용한다."""
from pathlib import Path
import tempfile,subprocess,sys,shutil,re
base=Path.cwd()
dst=Path(tempfile.mkdtemp(dir='lab')).resolve()
(dst/'src').mkdir();(dst/'lab').mkdir()
for f in ('app.manifest','build.rs','LICENSE','Cargo.lock'):
    shutil.copyfile(f,dst/f)
for f,name in [('시작하기.md','START.md'),('NOTICE.txt','NOTICE.txt')]:
    shutil.copyfile(base/'dist/B2'/f,dst/name)
s=Path('Cargo.toml').read_text()
s=re.sub(r'quick-xml = .*?windows-sys =', 'windows-sys =',s,flags=re.S)
s=s.replace('0.2.0-preview.1','0.1.0-preview.2').replace('"Win32_System_JobObjects",','')
(dst/'Cargo.toml').write_text(s)
def without(s,a,b):
    i=s.index(a)
    return s[:i]+s[s.index(b,i):]
for f in Path('src').glob('*.rs'):
    s=f.read_text(encoding='utf8')
    if f.name=='main.rs':
        s=without(s,'    let mut args','    ui::run()').replace('mod docs;','')
    elif f.name=='model.rs':
        s=s.replace('    pub relax: bool,','')
        s=without(s,'    if (48..=50)','    let q = Query')
    elif f.name=='ui.rs':
        s=without(s,'        (48,','        (10,')
        s=without(s,'        let mut dx=left+14;','        pos(13,')
        s=s.replace('left + 14, 225, w - left - right - 24, b - 389','left + 14, 186, w - left - right - 24, b - 350')
        s=without(s,'                    if self.v.mode>=48{','                    self.v.text = get')
        s=s.replace('if self.v.mode>=48 {self.v.selected.clear()}','')
        s=without(s,'                48..=50 =>','                46 =>')
        s=s.replace('if app.v.mode==48{48}else{10}','10')
        s=without(s,r'\n\n문서 비교는','"),\n                    w!("왜 같은')
    (dst/f).write_text(s,encoding='utf8')
subprocess.run(['cargo','generate-lockfile','--offline'],cwd=dst,check=True)
args=['cargo','test','--offline','--locked','--','--test-threads=1','--nocapture']
result=subprocess.run(args,cwd=dst,stdout=subprocess.PIPE,check=True)
text=re.sub('vault-[0-9]+-[0-9]+','시험폴더',result.stdout.decode())
Path('evidence/B2/tests.txt').write_text(text,encoding='utf8')
Path('dist/B2/tests.txt').write_text(text,encoding='utf8')
print(text.splitlines()[-2])
subprocess.run(['cargo','build','--offline','--release','--locked'],cwd=dst,check=True)
subprocess.run([sys.executable,base/'tools/package.py'],cwd=dst,check=True)
for f in (dst/'dist/B2').iterdir():
    if f.is_file():shutil.copyfile(f,base/'dist/B2'/f.name)
