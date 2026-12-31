# 검색냥 · HackNyang Finder

Windows x64용 로컬 파일 검색기입니다. 0.1.0-preview.1은 선택한 범위를 읽고 정리 계획까지 보여 줍니다. 실제 자료를 이동하거나 지우는 명령은 없습니다. 설치·로그인·관리자 권한 없이 실행합니다.

**[시작 안내](START.md) · [개발 상태와 로드맵](STATUS.md) · [시험 결과와 한계](REPORT.md)**

- 실행 파일은 `dist\HackNyangFinder.exe`입니다. 버전별 ZIP과 SHA-256 목록도 같은 폴더에 있습니다.
- `dist\A\HackNyangFinder.exe`는 검색과 용량 분석을 처음 확인한 중간본입니다. 최종본에는 런타임 정적 연결과 추가 검증이 반영돼 있습니다.
- [검색](evidence/search.png), [용량](evidence/space.png), [중복 비교](evidence/duplicates.png), [정리 계획](evidence/plan.png), [시험 복원](evidence/restore.png)은 자동화가 실제 창을 캡처한 화면입니다. 경로가 있는 부분은 흰색으로 가렸습니다.

## 빌드

Windows x64, Rust stable MSVC, Visual Studio 2022 C++ Build Tools와 Windows SDK가 필요합니다. Python 3.13은 검증과 패키징에만 사용합니다. 고정한 두 패키지는 windows-sys 0.61.2와 windows-link 0.2.1입니다. 로컬 캐시가 없다면 처음에만 Cargo가 패키지를 받아야 합니다.

```powershell
cargo build --release --locked
cargo test --locked -- --test-threads=1
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

검증 PC에는 rustfmt와 Clippy 구성 요소가 없어 마지막 두 명령은 실행되지 못했습니다. `.cargo/config.toml`에 한 번에 한 빌드 작업과 MSVC 런타임 정적 연결을 지정했습니다. 파일 위치는 Cargo가 출력하는 실제 경로를 확인하세요.

## 자동화 재현

위 테스트에서 제외되는 두 건은 아래에서 따로 실행합니다. 같은 PC의 다른 작업을 고려해 한 줄씩 끝난 뒤 진행합니다. 크기가 큰 부하 시험은 메모리에만 자료 10만 건을 만듭니다. 시험 자료와 저널은 고유한 `lab` 하위에 남기며 기존 파일을 덮어쓰지 않습니다. 새 저장소에서는 먼저 일반 테스트를 실행해 lab을 만드세요.

```powershell
$env:PYTHONUTF8 = '1'
$debug = cargo test --locked --no-run --message-format=json | ForEach-Object { ConvertFrom-Json $_ } | Where-Object { $_.profile.test -and $_.executable } | Select-Object -Last 1
python tools/restore.py $debug.executable
$release = cargo test --locked --release --no-run --message-format=json | ForEach-Object { ConvertFrom-Json $_ } | Where-Object { $_.profile.test -and $_.executable } | Select-Object -Last 1
python tools/metrics.py $release.executable
python tools/package.py --gui
```

마지막 명령은 dist의 최종 EXE·ZIP·해시를 다시 만들고 새 폴더에 풀어 검사합니다. 기존 ZIP을 그대로 검사하려면 별도 폴더에 풀고 `python tools/gui.py <풀어놓은_EXE_경로>`를 실행하세요. 패키징에는 이 저장소의 라이선스와 해당 Rust 도구의 표준 라이브러리 고지 원본이 필요합니다.

## 코드 길잡이

| 파일 | 하는 일 |
|---|---|
| scan.rs | 로컬 범위, 파일 핸들 정보, 변경 감시와 재열거 |
| query.rs | 한글 검색, 조건 해석, 평문 해독과 후속 문서 추출 인터페이스 |
| model.rs, ui.rs | 작업 세대와 취소, 표시할 행 번호, Win32 가상 목록 |
| space.rs | 하드링크를 한 번만 센 할당량, 폴더 비교 |
| digest.rs, plan.rs | CNG SHA-256, 전체 대조, 보호·제외 규칙, 계획 |
| check.rs, vault.rs | 시험 빌드 전용 인수 시험, 생성 자료 보관·복원 및 중단 복구 |

[Windows의 파일 식별 정보](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_id_info), [파일 속성](https://learn.microsoft.com/en-us/windows/win32/fileio/file-attribute-constants), [변경 알림](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-findfirstchangenotificationw), [핸들 기반 변경](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-setfileinformationbyhandle)을 참고했습니다. 자체 코드에 Apache-2.0을 적용합니다. 외부 구성 요소는 [고지](NOTICE.txt)를 확인하세요.
