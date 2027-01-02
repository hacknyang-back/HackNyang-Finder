# 검색냥 빌드와 시험

## v0.5.0-preview.1 재현과 재다운로드 검사

장시간 시험 대상의 제품·패키지 입력은 f383acedb22db9ed93696b8aad5f9d679801d398입니다. 캡처 도구 보완은 94c4af5입니다. 아래에서는 발행 태그를 별도 복제합니다. 기존 main 전환 안내는 07용입니다. 기존 작업 폴더나 설치본에 덮어쓰지 마세요.

~~~powershell
git clone --single-branch --branch v0.5.0-preview.1 https://github.com/hacknyang-back/HackNyang-Finder.git Finder08-check
Set-Location Finder08-check
git status --short --branch
git diff --exit-code f383acedb22db9ed93696b8aad5f9d679801d398 HEAD -- src .cargo Cargo.toml Cargo.lock app.manifest build.rs START.md LICENSE NOTICE.txt tools/build.py tools/codec.cmd tools/package.py
New-Item -ItemType Directory lab/tmp, lab/results/E, lab/results/08, lab/final
$env:TEMP = $env:TMP = "$pwd\lab\tmp"
$env:PYTHONUTF8 = "1"
~~~

- C 로컬 NTFS의 새 폴더에서 진행합니다. 아래 빌드 요건과 잠금 파일을 확인하고 각 명령 직후 종료 코드를 확인합니다. 한 번에 빌드나 부하 시험 하나만 실행합니다. DPAPI 저장 시험은 정상 Windows 사용자 세션의 전용 합성 자료로 실행합니다.
- 아래 일반 절차의 서식·검사·두 구성 Clippy를 실행하고 고지 재생성 뒤 Git 내용 차이가 없는지 확인합니다. 영상 제외, 기본 빌드 순으로 실행한 뒤 일반 Rust 시험과 독립 복원 시험을 합니다. 기존 ZIP을 보존하려면 별도 작업본을 사용하세요.
- **사진 자료를 먼저 생성합니다.** 아래 scenes.ps1 -Final 실행 후 lab/corpus 기록, independent08.py before, accuracy08, score08.py, independent08.py after 순입니다. 이어서 pipes08과 f21_f26, 모음·관련본·분석·격리·수업·가족·격자 시험을 진행합니다. lab/corpus를 만들기 전에 family08.py를 실행하면 시험 자료를 찾지 못합니다.
- 추가로 `python tools/product08.py`는 긴 한글 경로·즐겨찾기·재연결·판별 비교를, `python tools/identity08.py`는 준비와 확인 사이의 실제 NTFS 디렉터리 교체를 검증합니다. `python tools/delivery08.py`는 이 작업본에서 직접 만든 ZIP을 새 폴더에 풀고 해시와 버전을 확인한 뒤 새 프로세스에서 두 번째 판만 검사합니다. 이 세 도구는 기존 사용자 파일을 인자로 요구하지 않습니다.
- 아래 final_check.py와 --performance를 순서대로 실행합니다. measure08.py compare의 인자는 감사 기준, 08 1차, 08 서랍판의 기본 EXE 세 개입니다. 현재 빌드는 자동으로 마지막에 추가됩니다. compare08.py index에는 같은 순서에 현재판까지 더해 네 개의 최적화된 시험 EXE를 넘깁니다. 사진 32,000장 생성과 hour32는 다른 부하 시험 종료 후에만 실행합니다.
- 이전 결과와 이번 결과를 구별합니다. [시험표](CHECK08.md)에 실물 장치·입력기·다른 Windows 환경의 남은 검증과 패키지별 해시를 기록했습니다. 아래의 기존 단계별 기록은 당시 버전에 대한 설명입니다.

### 최종판의 추가 확인

- 일반 시험에서 drawer::tests::protected_restart와 memory::tests::f04_f05_protected_snapshot을 확인합니다. 기록 폴더는 저장소 아래의 고유 시험 경로입니다. 실제 계정의 검색냥 기록을 삭제하거나 교체하지 마세요.
- 사진 격자 검사는 python tools/tiles08.py로 실행합니다. x64의 DC와 비트맵 핸들을 전달하는 검사입니다. 색상 135개와 선택 경로를 대조합니다. 한 시간 검사는 아래 생성 절차 뒤 Python 표준 출력의 UTF-8을 유지하도록 실행합니다. Windows PowerShell의 파일 리디렉션으로 로그가 UTF-16으로 변환될 수 있습니다.

~~~powershell
python -c "import subprocess,sys; f=open('lab/final/hour.log','xb'); subprocess.run([sys.executable,'-u','tools/measure08.py','hour32'],stdout=f,stderr=subprocess.STDOUT,check=True)"
if ($LASTEXITCODE) { throw '장시간 시험' }
python tools/hour_report08.py lab/final/hour.log
if ($LASTEXITCODE) { throw '캡처 및 관측 결과' }
~~~

- 3회 유휴, 조작 100회, 사진 32,000장 해독 완료, 대량 캡처 성공, 3,600초 이상 관측, 종료 및 원본 대조를 한 회차로 확인합니다. lab/results/08/photos32.png도 직접 확인합니다. 이전 회차의 결과는 덮어쓰지 않습니다.
- 발행 태그와 같은 도구·빌드 환경에서 재현한 뒤 공개 ZIP과 SHA256SUMS.txt를 별도로 **lab/download**에 내려받습니다. python tools/delivery08.py --download는 실행에 앞서 두 파일과 로컬 배포물의 전체 바이트를 비교합니다. 이어 내부 파일 여섯 개, 실행본 해시, 문서와 창 버전, 두 판의 사본, 다시 연 사본의 연결과 PNG를 확인합니다. 컴파일러나 라이브러리가 다르면 PE의 /Brepro 옵션만으로 동일한 바이트를 보장할 수 없습니다.

## 08 후속판의 독립 검증 순서

제품·시작 안내 기준은 196b0e575a78786298738e22b8a401f9ffadab29다. 07 감사, 08 1차와 후속판의 실행 파일과 최적화된 시험 바이너리를 별도 작업본에 둔다. 원래 작업 폴더에 있는 기존 검증 파일은 교체하지 않는다. 아래 시험 전에는 먼저 기존 08 절차의 일반 검사와 두 빌드, 패키지 내부 검증, 배포형 GUI·성능, 정답 자료 생성과 채점을 마친다. 새 로컬 시험용 ZIP은 패키지 회귀에만 쓴다. 원격 동작은 없다.

- Rust 일반 시험은 한 스레드로 실행한다. drawer::tests::f05_interrupt_and_resume이 격리한 시험 자식을 종료해 같은 시험 기록을 재개한다. cargo test --locked --offline f21_f26 -- --ignored --nocapture는 배포형 문서 분석 자식이 있어야 하므로 빌드 뒤에 독립 실행한다. 일반 시험의 기존 5개 독립 경로도 각각 실행한다.
- python tools/measure08.py compare <07 EXE> <08 1차 EXE> 및 python tools/compare08.py index <07 시험 EXE> <08 1차 시험 EXE> <후속 시험 EXE>를 각각 한 번에 하나씩 실행한다. 비교 표본을 판정 전에 고정하고 첫 결과를 남긴다. tools/profile08.py는 모든 버전의 EXE를 순서대로 인자로 받아 첫 입력을 세 구간으로 나눈다.
- tools/drawer08.py는 두 판의 파일 집합과 모든 바이트를 tools/drawer_truth.py로 대조한다. tools/resume08.py는 로컬 사본의 취소·이어가기와 대상 편집, tools/family08.py는 두 기기 날짜와 연사·행사 및 일반 사본, tools/tiles08.py는 보이는 격자 색과 상세 경로, tools/lesson_cost08.py는 사람이 지정하는 경로의 모의 파일 작업량을 각각 검사한다. Python 표준 라이브러리와 시스템 API를 쓴다.
- lab/corpus와 lab/photos32는 이번 작업본에서 직접 만든 새 폴더만 가리켜야 한다. 60분 시험은 python -u tools/measure08.py hour32 단독으로 실행한다. 3회 유휴와 100회 조작, 32,000장 분석 중 240회 입력·선택, 취소·전체 담기와 분석 재시작, 최종 원본 대조를 각각 기록한다. 60분 이전 종료 시 다른 실행의 시간을 합산하지 않는다.
- 고대비 설정, 키보드 입력기나 배율을 바꾸지 않는다. 모의 창과 실제 창을 구별한다. 실물 장치·변환 엔진 시험은 별도 승인된 대상이 있을 때만 수행한다.

## 08 로컬 개발 검증

감사 기준 cbadbede16a8ae91daf7d30856b8343bd6e88241에서 시작한 feature/finder-08-virtual-collections에서 진행했습니다. 아래 과거 main 전환·공개 절차는 이번 단계에 적용하지 않습니다. Windows x64에서 현재 코드 커밋을 빈 C 시험 작업본에만 로컬 복제합니다. 다른 저장소와 target, dist, lab을 공유하지 않습니다.

- 아래 기존 잠금·오프라인 절차로 fmt, check --tests, Clippy 두 구성, 일반 Rust 시험, HWP_FIXTURE와 독립 복원, 고지, 영상 제외·포함 빌드, final_check.py 기본과 --performance를 순서대로 실행합니다. 로컬 시험 ZIP은 기존 final_check 전용입니다. 고지 스크립트가 생성한 내용에 차이가 없는지 확인합니다. 현재 사용자 DPAPI를 쓸 수 있는 정상 Windows 세션이 필요합니다.
- 아래 명령은 새 시험 작업본 루트에서 하나씩 실행합니다. PowerShell에서 네이티브 명령 바로 뒤에 if ($LASTEXITCODE -ne 0) { throw '검사 중단' }을 적용합니다. TEMP, TMP는 작업본 아래 lab/tmp에 두고 PYTHONUTF8을 1로 둡니다. CPU, 물리·커밋 여유와 디스크 가용량을 먼저 확인합니다. 실행 중인 다른 시험이 끝날 때까지 기다립니다.
- tools/scenes.ps1은 시험용 파일만 새 하위 폴더에 생성합니다. 개발 시드 12000, 평가 시드 203000입니다. 최종 자료로 조정할 경우 새 평가군이 필요합니다. tools/score08.py는 별도 채점기입니다.

~~~powershell
$case = & .\tools\scenes.ps1 -Final
$case | Set-Content -Encoding ascii lab/corpus
cargo test --locked --offline accuracy08 -- --ignored --nocapture
if ($LASTEXITCODE) { throw '정확도' }
python tools/score08.py lab/pairs.tsv
if ($LASTEXITCODE) { throw '채점' }
cargo test --locked --offline pipes08 -- --ignored --nocapture
if ($LASTEXITCODE) { throw '격리 파이프' }
$exe = (Resolve-Path target/release/HackNyangFinder.exe).Path
python tools/collections08.py $exe
if ($LASTEXITCODE) { throw '모음' }
foreach ($script in 'contract08','audit08','cases08') {
    python "tools/$script.py"
    if ($LASTEXITCODE) { throw $script }
}
foreach ($mode in 'quick','active') {
    python tools/measure08.py $mode
    if ($LASTEXITCODE) { throw $mode }
}
python tools/compare08.py aux
if ($LASTEXITCODE) { throw '보조 작업' }
~~~

10만 건 성능 검사에서 만든 최적화된 Rust 시험 실행 파일에 --ignored feature_scale08 --nocapture를 전달하면 특징 크기별 시험을 별도로 실행합니다. 07 검증본과 08 검증본을 준비한 뒤 다음 비교 도구를 사용합니다.

| 도구 | 입력과 의미 |
|---|---|
| python tools/measure08.py compare | 끝에 07 앱 EXE 경로를 추가합니다. 같은 1만 개 표본에서 7회 시작 및 5회차 재검색을 번갈아 잽니다. |
| python tools/compare08.py index | 07과 08의 최적화된 Rust 시험 EXE 경로를 순서대로 추가합니다. 한 회차당 96개 질의를 5회 교대합니다. |
| python tools/job08.py | 07 앱 EXE 경로를 추가합니다. 시험용 Job으로 두 앱과 각각의 자식 비용을 합산합니다. |
| python tools/measure08.py hour | 실제 60분입니다. 유휴 3구간, 100회 상호작용과 이후 관찰을 분리합니다. 관측 공백을 확인합니다. |

추가 검사로 python tools/review08.py를 사용합니다. 정확도 검사 직전에는 python tools/independent08.py before로 독립 표본 목록을 새로 고정하고 채점 후에는 같은 스크립트의 after로 검증합니다. 이전 목록을 덮어쓰지 않습니다.

장시간 실파일 검사에는 아래 명령을 씁니다. 기존 hour와 중복 실행하지 않습니다. 자료 생성 뒤 첫 검사는 전체 해시를 구하므로 60분 창 관찰은 그 다음에 시작합니다.

~~~powershell
$photos = & .\tools\photos32.ps1
$photos | Set-Content -Encoding ascii lab/photos32
python -u tools/measure08.py hour32
if ($LASTEXITCODE) { throw '장시간 관찰' }
~~~

앱 대상은 항상 검증 작업본의 target/release/HackNyangFinder.exe입니다. 다른 CLI·실제 사진·개인 교재·백업 폴더는 등록하지 마세요. 결과와 캡처는 lab에만 둡니다. [실측과 한계](CHECK08.md)를 함께 확인하세요.

## 기존 절차

사용할 때는 [시작 안내](START08.md)를 따라 ZIP만 풀면 됩니다. 이 문서는 직접 빌드하거나 시험을 다시 실행할 때 쓰세요.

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
- 기본 빌드는 컴파일할 때 로컬 경로를 치환하고 정적 런타임을 연결합니다. [포장 도구](../../tools/package.py)는 개인 경로와 시험 코드 표식을 검사하고 영상 기능을 확인합니다.
- 공개할 파일은 `dist/Release`의 **영상 포함 ZIP 한 개와 SHA256SUMS.txt**입니다. ZIP의 검증값은 바깥 파일에, 실행 파일의 검증값은 ZIP 안에 적습니다.
- [최종 검사](../../tools/final_check.py)는 ZIP을 새 폴더에 풀고 구성과 해시를 대조합니다. 시험용 그림과 소리, 문서, 임시 폴더는 `lab`에 만들고 새 검사 기록과 화면 사진은 `lab/results`에 둡니다. 과거 [시험 기록](../../evidence/E)은 그대로 남깁니다.
- 끝으로 시험 파일 1만 개를 이용한 창의 응답 속도와 합성 10만 건의 메모리 검색을 따로 잽니다. 외부 공개 문서의 호환성과 실제 장치 시험은 자동 실행에 포함되지 않습니다.

### 수업과 대용량 파일의 별도 재현

후속 실행 코드가 있는 작업본을 현재 디렉터리로 쓰고, 다음 도구는 이후 기록 커밋의 tools에서 실행한다. previous_class08.py는 기존 08 배포형 EXE 경로를 인자로 받아 합성 교재에 고정 모음을 두 번 구성한다. large08.py는 32MiB 한 파일, 진행률 50%를 가정해 전체와 조각을 각각 세 번 측정한다. 같은 양의 원본과 완성본을 검증한다. hour_report08.py는 60분 단일 실행의 UTF-8 로그 경로를 인자로 받는다. 앞 회차와 이어 붙이지 않는다.

후속판에서 tools/drawer_more08.py는 필터 변경·정렬·서랍 간 재사용·선명한 사진과 흐린 사진 보존·큰 글씨 창을 확인한다. tools/worker_exit08.py는 같은 작업본의 lab/corpus가 필요하다. 직접 실행한 프로세스의 스레드 ID 집합에 분석 중 추가된 항목이 모두 사라지는 시점과 자식 0개 확인 시간을 구별한다. 두 도구도 한 번에 하나만 실행한다.

### 실제 사진 후보 1,600쌍의 별도 확인

같은 작업본의 photos32.ps1로 생성한 자료와 lab/photos32가 필요합니다. hour32와 동시에 실행하지 않습니다. `python tools/pairs32.py --small`로 처음 40장과 시험 창의 두 캡처 옵션을 확인한 뒤 `python -u tools/pairs32.py`로 전체를 검사합니다. 각 후보의 두 행에서 파일명과 번호를 읽고, 생성 규칙상 스무 장마다 마지막 두 장이 한 쌍인 정답과 대조합니다. 실제 Windows 시험 창의 캡처는 lab/results에만 남깁니다. 창을 읽지 못했다면 메시지·목록 대조와 화면 증거 수집 결과를 구분합니다.
