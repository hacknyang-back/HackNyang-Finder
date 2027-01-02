"""Windows 대상에 실제 링크되는 패키지의 고지를 설치된 소스와 대조한다."""
from pathlib import Path
import tomllib,subprocess,json
def cargo(*args):
    return subprocess.check_output(['cargo',*args,'--offline','--locked'],encoding='utf8')
data=json.loads(cargo('metadata','--format-version=1','--filter-platform=x86_64-pc-windows-msvc'))
used={s.removesuffix(' (proc-macro)') for s in cargo('tree','--prefix','none','--format','{p}','--target','x86_64-pc-windows-msvc').splitlines()}
rust_version=subprocess.check_output(['rustc','--version'],text=True).split()[1]
version=tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8-sig"))["package"]["version"]
notes=[f"""파인더 HackNyang Finder (예전 이름: 검색냥) {version}
자체 코드와 선택 음향 지문 및 영상 비교 모듈에 Apache-2.0을 적용합니다.
그림 비교는 Windows Imaging Component를, 선택 영상 비교는 Windows Media Foundation을 사용합니다.
이 기능들은 Windows 라이선스가 적용되는 시스템 구성 요소입니다. 코덱, Windows DLL, 시험용 인코더를 배포하지 않습니다.
MP3 해독과 재생은 Windows 시스템의 Media Foundation과 WinMM 기능을 사용합니다. 외부 음향 지문 라이브러리는 포함하지 않습니다. LICENSE를 참고하세요.
본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.
HWP 레코드 해석 코드는 이 프로젝트에서 작성했습니다. 복합 파일 읽기는 아래 cfb를 사용합니다.
Rust {rust_version} 표준 라이브러리의 고지는 Rust-COPYRIGHT-library.html에 있습니다.
MSVC 14.44 런타임을 정적으로 연결했습니다. 시스템 DLL과 맑은 고딕은 동봉하지 않습니다.
Windows 대상의 외부 패키지는 각 패키지가 허용하는 MIT 조건으로 사용합니다. unicode-ident에는 Unicode-3.0도 적용됩니다. 아래는 버전, 출처와 원문입니다."""]
for item in data['packages']:
    name=item['name']+' v'+item['version']
    if not item['source'] or name not in used:continue
    assert 'MIT' in item['license']
    base=Path(item['manifest_path']).parent
    path=next(p for p in ['LICENSE-MIT','LICENSE-MIT.md','LICENSE','LICENSE.md'] if (base/p).is_file())
    contents=(base/path).read_text(encoding='utf8')
    assert 'permission is hereby granted' in contents.lower()
    notes.append(name+'\n'+(item['repository'] or 'https://crates.io/crates/'+item['name'])+'\n'+contents)
    print(name)
    if 'Unicode-3.0' in item['license']:
        notes[-1]+='\n'+(base/'LICENSE-UNICODE').read_text(encoding='utf8')
assert len(notes)==25
Path('NOTICE.txt').write_text('\n\n'.join(notes),encoding='utf8',newline='\n')
