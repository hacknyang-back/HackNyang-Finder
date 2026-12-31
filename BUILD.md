# 검색냥 빌드와 시험

사용할 때는 [시작 안내](START.md)를 따라 ZIP만 풀면 됩니다. 이 문서는 직접 빌드하거나 시험을 다시 실행할 때 쓰세요.

## 준비

- Windows x64, Rust stable MSVC와 rustfmt, Clippy, Visual Studio 2022 C++ Build Tools, Windows SDK, Python 3.13으로 확인했습니다. [시험 환경](REPORT.md)에 버전을 적었습니다.
- Cargo.lock의 Windows 의존성과 Rust의 저작권 문서가 로컬에 준비되어 있어야 합니다. 처음 준비할 때는 `cargo fetch --locked --target x86_64-pc-windows-msvc`로 의존성을 받을 수 있습니다.
- 프로젝트 루트에서 PowerShell로 한 줄씩 실행하세요. 실패하면 그 단계에서 멈추고 출력된 오류를 확인하세요. 빌드와 성능 측정을 겹치지 마세요.

## 집에서 소스 가져오기

공식 원격에 `main`이 올라온 것을 확인하고 아래 방법 중 하나를 선택하세요. 처음 받을 때는 새 폴더를 만들 상위 폴더에서 실행합니다.

```powershell
git clone --branch main --single-branch https://github.com/hacknyang-back/HackNyang-Finder.git HackNyang-Finder
Set-Location .\HackNyang-Finder
```

이미 복사본이 있으면 해당 저장소에서 아래 명령을 실행합니다. 변경 파일이 있거나 다른 프로젝트라면 먼저 멈추세요. 이력이 갈라진 경우 자동으로 병합하지 않습니다.

```powershell
git status --short --branch
git remote -v
git switch main
git pull --ff-only https://github.com/hacknyang-back/HackNyang-Finder.git main
```

원격에 아직 올라오지 않았다면 전달받은 최신 번들이 있는 폴더에서 아래 명령으로 새 복사본을 만듭니다. 빈 폴더 이름을 사용하세요.

```powershell
git bundle list-heads .\Finder.bundle
git clone --branch main --single-branch .\Finder.bundle HackNyang-Finder
Set-Location .\HackNyang-Finder
git remote set-url origin https://github.com/hacknyang-back/HackNyang-Finder.git
```

어떤 방법으로 받았든 `git rev-parse HEAD`로 인계받은 커밋과 같은지 확인합니다. `git status --short --branch`로 작업 파일을 확인한 다음 아래 순서로 시험합니다. 개발용 창만 열 때는 준비를 마치고 `cargo run --locked --offline`을 실행합니다. 시험 중에는 창을 닫아 두세요.

## 코드와 시험용 복원 확인

```powershell
$env:PYTHONUTF8 = '1'
New-Item -ItemType Directory -Force lab/results/E | Out-Null
cargo fmt --check
cargo check --tests --locked --offline
cargo clippy --all-targets -- -D warnings
cargo clippy --no-default-features --features fingerprint --all-targets -- -D warnings
$tests = cargo test --locked --offline -- --test-threads=1 --nocapture
$tests | Select-Object -Last 4
($tests | Select-String 'HWP_FIXTURE').ToString().Split(' ')[-1] | Set-Content -Encoding ascii lab/hwp-case
$debug = cargo test --locked --offline --no-run --message-format=json | ForEach-Object { ConvertFrom-Json $_ } | Where-Object { $_.profile.test -and $_.executable } | Select-Object -Last 1
python tools/restore.py $debug.executable
```

일반 시험에서 건너뛴 두 항목 중 하나는 위 복원 검사입니다. 시험 빌드에서 직접 생성한 자료만 보관하고 복원합니다. 다른 하나는 아래의 마지막 성능 검사입니다.

## 패키지 만들기와 실행 확인

```powershell
python tools/notices.py
python tools/build.py --without-video
python tools/build.py
python tools/final_check.py
python tools/final_check.py --performance
```

- 영상 모듈 없이 다른 기능이 동작하는지 확인할 때만 `lab/NoVideo`에 시험용 EXE를 만듭니다.
- 기본 빌드는 컴파일할 때 로컬 경로를 치환하고 정적 런타임을 연결합니다. [포장 도구](tools/package.py)는 개인 경로와 시험 코드 표식을 검사하고 영상 기능을 확인합니다.
- 공개할 파일은 `dist/Release`의 **영상 포함 ZIP 한 개와 SHA256SUMS.txt**입니다. ZIP의 검증값은 바깥 파일에, 실행 파일의 검증값은 ZIP 안에 적습니다.
- [최종 검사](tools/final_check.py)는 ZIP을 새 폴더에 풀고 구성과 해시를 대조합니다. 시험용 그림과 소리, 문서, 임시 폴더는 `lab`에 만들고 새 검사 기록과 화면 사진은 `lab/results`에 둡니다. 과거 [시험 기록](evidence/E)은 그대로 남깁니다.
- 끝으로 시험 파일 1만 개를 이용한 창의 응답 속도와 합성 10만 건의 메모리 검색을 따로 잽니다. 외부 공개 문서의 호환성과 실제 장치 시험은 자동 실행에 포함되지 않습니다.
