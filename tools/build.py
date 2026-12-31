"""빌드한 PC의 계정 경로를 배포 파일에 넣지 않는다. 환경은 이 Cargo 자식에만 적용한다."""
import os,subprocess,sys,json
from pathlib import Path
env=os.environ.copy()
data=json.loads(subprocess.check_output(['cargo','metadata','--offline','--locked','--format-version=1','--filter-platform=x86_64-pc-windows-msvc']))
flags=['-C','target-feature=+crt-static']
for item in sorted(data['packages'],key=lambda p:p['name']):
    directory=Path(item['manifest_path']).parent
    public='deps/'+item['name'] if item['source'] else 'finder'
    for root in {str(directory),directory.as_posix()}:
        flags.append('--remap-path-prefix='+root+'='+public)
env['CARGO_ENCODED_RUSTFLAGS']='\x1f'.join(sorted(flags[2:])+flags[:2])
if '--bench' in sys.argv:
    res=subprocess.check_output(['cargo','test','--offline','--release','--locked','--no-run','--message-format=json'],env=env)
    binaries=[row['executable'] for row in map(json.loads,res.splitlines()) if row.get('executable') and row.get('profile',{}).get('test')]
    subprocess.run([sys.executable,'tools/metrics.py',binaries[-1]],check=True)
elif '--without-video' in sys.argv:
    subprocess.run(['cargo','build','--release','--offline','--locked','--no-default-features','--features','fingerprint'],env=env,check=True)
    subprocess.run([sys.executable,'tools/package.py','--without-video'],check=True)
elif '--size' in sys.argv:
    subprocess.run(['cargo','build','--release','--no-default-features','--offline','--locked'],env=env,check=True)
    print('without fingerprint',Path('target/release/HackNyangFinder.exe').stat().st_size)
else:
    subprocess.run(['cargo','build','--release','--offline','--locked'],env=env,check=True)
    subprocess.run([sys.executable,'tools/package.py'],check=True)

