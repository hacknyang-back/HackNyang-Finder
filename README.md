# 검색냥 · HackNyang Finder

Windows x64 무설치 파일 검색기입니다. **v0.4.0-preview.1 · 체크포인트 E**에서는 이름과 초성, 평문, HWPX·DOCX·PDF·HWP 본문을 검색합니다. MP3의 태그와 소리, 그림의 픽셀, 강의 영상의 여러 장면을 비교합니다. 선택한 폴더의 점유 공간과 완전 중복을 확인하고 계획을 미리 볼 수 있습니다. 실제 자료 이동과 삭제는 잠겨 있습니다.

[시작 안내](START.md) · [개발 기록과 로드맵](STATUS.md) · [인수 시험과 성능](REPORT.md) · [고지](NOTICE.txt)

- [최종 EXE](dist/HackNyangFinder.exe) · [최종 ZIP](dist/HackNyangFinder-0.4.0-preview.1-windows-x64.zip) · [해시](dist/SHA256SUMS.txt)
- [영상 제외판 ZIP](dist/NoVideo/HackNyangFinder-0.4.0-preview.1-windows-x64-no-video.zip) · [영상 제외판 해시](dist/NoVideo/SHA256SUMS.txt)
- [IP 차이 확대](evidence/E/ip-diff.png) · [명령 한 글자](evidence/E/command-diff.png) · [같은 도입부](evidence/E/opening.png) · [자막 차이](evidence/E/subtitles-diff.png)
- [D 보관본](dist/D/HackNyangFinder-0.3.0-preview.1-windows-x64.zip)
- [C2 EXE](dist/C2/HackNyangFinder.exe) · [C2 ZIP](dist/C2/HackNyangFinder-0.2.0-preview.2-windows-x64.zip) · [C2 해시](dist/C2/SHA256SUMS.txt)
- [음악 태그](evidence/E/tags.png) · [재인코딩](evidence/E/recording.png) · [공통 도입부](evidence/E/different.png) · [무음](evidence/E/silence.png)
- [B2 EXE](dist/B2/HackNyangFinder.exe) · [B2 ZIP](dist/B2/HackNyangFinder-0.1.0-preview.2-windows-x64.zip) · [B2 해시](dist/B2/SHA256SUMS.txt)
- [문서 검색](evidence/E/doc-search.png) · [그림만 변경](evidence/E/comparison.png) · [표의 숫자 변경](evidence/E/numbers.png) · [관련 버전](evidence/E/versions.png)
- [파일 찾기](evidence/E/search.png) · [용량](evidence/E/space.png) · [완전 중복](evidence/E/duplicates.png) · [정리 계획](evidence/E/plan.png) · [시험 복원](evidence/E/restore.png)

본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.

## 프로젝트 구조

scan.rs는 선택 범위의 파일 ID를 확인하고 변경을 감시합니다. query.rs와 model.rs가 검색 조건과 작업 취소를 처리하고 ui.rs가 가상 목록을 그립니다. space.rs, digest.rs, plan.rs가 점유량·전체 대조와 읽기 전용 계획을 맡습니다. check.rs와 vault.rs는 시험 빌드에서만 사용합니다.

src/docs 아래의 package.rs가 HWPX와 DOCX의 ZIP과 XML을, pdf.rs가 제한된 PDF 텍스트를, legacy.rs가 HWP 5.x 레코드를 읽습니다. worker.rs는 분석 프로세스와 제한된 크기의 메시지를 교환합니다. view.rs가 문서 검색, 버전 이름 묶기와 비교를 담당합니다. 검색 내용은 파일에 저장하지 않습니다.

src/music/mp3.rs가 태그와 연속 프레임을 검사하고 decode.cpp가 별도 프로세스에서 Windows Media Foundation으로 소리를 읽습니다. fingerprint.rs는 선택 기능입니다. 기본 빌드에 들어 있지만 사용자가 켜야 비교합니다. 시험용 인코더는 tools/make_music.cpp에만 있습니다.

src/visual에서 그림과 강의 영상을 읽고 ui_viewer.rs에서 두 장면을 확대합니다. Windows에 있는 기능만 이용합니다. 영상 제외판은 video 기능을 빼고 fingerprint만 켜서 만듭니다. 영상 엔진을 동봉하지 않습니다.

## 재현

Rust stable x86_64-pc-windows-msvc, Visual Studio 2022 C++ Build Tools, Windows SDK, 시험 도구용 Python 3.13이 필요합니다. 실제 EXE 사용에는 Python이 필요 없습니다. Cargo.lock의 Windows 패키지들이 로컬에 있다는 전제입니다. 빌드와 부하 시험은 순차 실행합니다. 테스트 자료는 lab 아래에 생성합니다.

```powershell
$env:PYTHONUTF8 = '1'
New-Item -ItemType Directory -Force lab,evidence/E | Out-Null
cargo check --tests --locked --offline
cargo fmt --check
cargo clippy --all-targets -- -D warnings
$tests = cargo test --locked --offline -- --test-threads=1 --nocapture
$tests
($tests | Select-String 'HWP_FIXTURE').ToString().Split(' ')[-1] | Set-Content -Encoding ascii lab/hwp-case
$debug = cargo test --locked --offline --no-run --message-format=json | ForEach-Object { ConvertFrom-Json $_ } | Where-Object { $_.profile.test -and $_.executable } | Select-Object -Last 1
$env:FINDER_EVIDENCE = 'E/'
python tools/restore.py $debug.executable
python tools/notices.py
python tools/build.py --without-video
python tools/build.py
python tools/final_check.py
python tools/final_check.py --performance
```

배포 빌드는 tools/build.py로 만듭니다. 라이브러리의 로컬 경로를 컴파일 중 치환하고 정적 런타임을 연결한 뒤 패키지에서 개인 경로와 시험 코드 표식을 검사합니다. tools/package.py를 단독으로 실행하면 경로가 남은 빌드를 거부할 수 있습니다. 최종 검사는 dist/D의 보관본과 dist 및 dist/NoVideo의 ZIP을 사용합니다. 실행하면 해당 검사 기록과 화면 사진이 갱신됩니다. 시험을 위해 만든 음악, 문서와 1만 파일은 lab에만 둡니다. 네트워크가 없어도 동작합니다.
