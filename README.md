# HackNyang Finder · 검색냥

**수업 자료를 찾고 가상 모음과 작업 서랍에서 배포 사본을 준비합니다.**

[시험판 받기 v0.5.0-preview.1](https://github.com/hacknyang-back/HackNyang-Finder/releases/tag/v0.5.0-preview.1)　·　Windows x64　·　[English](README.en.md)

**빠른 시작**　서명되지 않은 공개 시험판입니다. 해시 확인 후 새 폴더에 ZIP을 모두 풀고 HackNyangFinder.exe를 실행하세요.

시험 폴더를 등록하고 초성으로 파일을 찾은 뒤 학생용 사본에 해설이 빠졌는지 확인하세요.

<p align="center"><img src="evidence/08/drawer.png" width="620" alt="HackNyang Finder · 검색냥 — 수업 자료를 찾고 가상 모음과 작업 서랍에서 배포 사본을 준비합니다."></p>

<details>
<summary><strong>설치 파일과 SHA-256</strong></summary>

#### [v0.5.0-preview.1](https://github.com/hacknyang-back/HackNyang-Finder/releases/tag/v0.5.0-preview.1) · 2027-01-01 UTC

- [HackNyang-Finder-v0.5.0-preview.1-Windows-x64.zip](https://github.com/hacknyang-back/HackNyang-Finder/releases/download/v0.5.0-preview.1/HackNyang-Finder-v0.5.0-preview.1-Windows-x64.zip)  
  SHA-256 `8294411567c37b19c6ff9c83277f7511eba00dd4cb477475a7b40d256b2de1f9`

[SHA256SUMS.txt](https://github.com/hacknyang-back/HackNyang-Finder/releases/download/v0.5.0-preview.1/SHA256SUMS.txt)

실행 전 받은 파일의 SHA-256을 위 값과 대조하세요.

</details>

<details>
<summary><strong>검증 결과와 한계 · 개발 기록</strong></summary>

합성 사진 32,000장 분석 중 검색·선택·상세 표시 240회 p95는 47.165ms였습니다. 외장 장치 교체와 실제 IME 조합은 미확인입니다.

[설치·사용](https://github.com/hacknyang-back/HackNyang-Finder/blob/cda329fdb9fee931f1d131197c9fbbbff5262470/START.md) · [검증](https://github.com/hacknyang-back/HackNyang-Finder/blob/cda329fdb9fee931f1d131197c9fbbbff5262470/CHECK08.md) · [개발 기록](https://github.com/hacknyang-back/HackNyang-Finder/blob/cda329fdb9fee931f1d131197c9fbbbff5262470/CHANGELOG.md) · [계획·남은 검증](https://github.com/hacknyang-back/HackNyang-Finder/blob/cda329fdb9fee931f1d131197c9fbbbff5262470/ROADMAP.md)

</details>

---

> **상세 사용법과 개발 기록**

# 검색냥 · HackNyang Finder

## 수업마다 바뀌는 자료를 한 서랍에서 준비하세요

**Windows x64 · 08 공개 시험판 v0.5.0-preview.1 · 영상 비교 포함**

[사용 안내](docs/history/START08.md) · [개발 일지](docs/history/DEV_LOG.md) · [시험 결과와 제한](docs/history/CHECK08.md) · [빌드 방법](docs/history/BUILD08.md) · [변경 기록](CHANGELOG.md)

1. **찾기**　폴더를 등록하고 이름이나 초성을 입력하세요. `ㄷㅋ`로 도커를 찾습니다. 자주 쓰는 파일은 **Ctrl+I**로 즐겨찾기에 넣고 **Ctrl+Shift+I**로 다시 봅니다.
2. **모으기**　검색 결과나 가상 모음에서 필요한 자료를 고르고 **Ctrl+D**를 누르세요. **Ctrl+Shift+D**로 서랍을 열고 제외할 해설과 빠진 그림을 확인합니다. 자주 쓰는 서랍은 ★로 표시하세요.
3. **확인하고 내보내기**　검사 범위 밖의 로컬 NTFS 폴더를 고르고 **학생용 준비**를 누르세요. 최종 검수 목록에서 주의할 항목을 보고 미리보기로 돌아와 내보냅니다. 다음 시간에는 판 번호를 입력해 지난 구성과 비교하세요.

| 필요한 일 | 사용하는 기능 |
|---|---|
| 학기 내내 교재를 분류하고 새 교재도 찾기 | 조건이 바뀌는 자동 모음, 직접 지정하는 고정 모음, 태그 |
| 이번 수업에 쓸 목록을 고정하기 | 서랍에서 순서 변경, 제외, 빠진 자료 다시 연결, 최근 20회 편집 되돌리기 |
| 배포 전에 다시 확인하기 | 내용 변경과 직접 연결 차이, 확정 사본 재검수, 중단된 판 검증 후 재시도 |
| 가족에게 보여 줄 사진 고르기 | 사진 격자와 연속 사진 후보, 가상 날짜와 행사, 일반 사본 |

**기억과 보호**　기본값은 이 창에서만 기억합니다. 다음 수업에서도 쓰려면 **서랍 도구 → 내 PC에서 기억**을 선택하세요. 재시작 뒤 복사 재개는 저장을 선택한 경우에 가능합니다. 원본 이동·삭제·복원과 실제 정리 실행은 잠겨 있습니다.

**학생용 검수 범위**　직접 지정한 강사용 표시와 지원하는 HTML·Markdown 상대 참조를 검사합니다. 파일의 내용과 메타데이터는 그대로 복사됩니다. 원문에 이미 포함된 정답, 위치 정보, 개인정보와 외부·동적 주소를 직접 확인하세요. 변환냥과 OCR은 비활성 상태입니다. 판본 이력만으로 예전 파일을 복구할 수 없습니다.

## 시작하기

[GitHub 시험판과 변경 내역](https://github.com/hacknyang-back/HackNyang-Finder/releases/tag/v0.5.0-preview.1)에서 Windows x64 ZIP과 SHA256SUMS.txt를 함께 받으세요. **서명이 없는 공개 시험판**입니다. [해시 확인](docs/history/START08.md) 후 새 폴더에 압축을 전부 풀고 `HackNyangFinder.exe`를 실행하세요. 기존 설치 폴더는 유지하세요. Windows 10, 실제 외장 장치 교체, 전체 배율과 실제 입력기 검증은 [정식판 조건](ROADMAP.md)에 남아 있습니다.

| 단축키 | 동작 |
|---|---|
| Ctrl+F | 검색 칸으로 이동 |
| Ctrl+D / Ctrl+Shift+D | 선택 자료 담기 / 서랍 열고 닫기 |
| Ctrl+I / Ctrl+Shift+I | 즐겨찾기 추가 / 즐겨찾기만 보기 |
| Ctrl+Shift+C | 선택한 경로 복사. 공유할 때 개인 경로가 포함되는지 확인하세요. |
| Esc | 진행 중인 작업 취소 |

## 한 수업을 준비하는 두 화면

**해설을 남겨 두고 학생용 구성에서 제외하기**

아래 예시에서는 해설을 먼저 담고 강사용으로 표시했습니다. 그다음 검색 칸에 `-해설 -필요`를 입력해 13개를 더 담았습니다. 서랍에는 이미 담은 해설까지 14개가 있습니다. ★는 자주 쓰는 서랍입니다.

![파일 권한 수업의 강사용 해설 한 개와 직접 담은 자료 13개](evidence/08/drawer.png)

**빠진 그림을 채운 뒤 마지막으로 확인하기**

학생용 준비에서 빠진 그림을 참조 제안으로 담고 해설은 제외했습니다. 전체 15개 중 14개를 보낼 예정입니다. 아래에서 **직접 검수**로 표시된 네 파일은 그림의 메타데이터와 스크립트를 확인해야 합니다. 해결할 항목이 0개여도 원문의 개인정보와 답안은 남아 있을 수 있습니다.

![직접 검수할 네 파일과 제외된 한 항목이 표시된 학생용 최종 검수](evidence/08/student.png)

두 화면은 08 Windows 실행본에서 합성 교재로 촬영했습니다. 로컬 경로는 가렸습니다. 아래는 07부터 이어지는 비교 기능입니다.

## 화면으로 따라 하기

**교재 안에서 문장 찾기**

`도커 네트워크`를 입력하고 **문서 속 글자 찾기**를 누르세요. 결과를 선택하면 앞뒤 문장도 보입니다. ‘읽지 못함’인 문서는 검색어가 있는지 아직 알 수 없습니다.

![교재에서 도커 네트워크를 찾고 앞뒤 문장을 확인하는 화면](evidence/E/doc-search.png)

**숫자 한 자리만 바뀐 캡처 찾기**

Ctrl을 누른 채 두 파일을 고른 다음 **그림 비교 → 나란히 보기 → 차이 강조**를 누르세요. 그림을 클릭하면 양쪽의 같은 위치가 확대됩니다.

![IP 주소 마지막 숫자가 다른 위치를 확대해 색으로 표시한 화면](evidence/E/ip-diff.png)

화면의 파일은 시험용으로 만들었습니다. `10.24.0.8`, `10.24.0.9`와 문장 검색 시험의 `10.0.0.1`은 모두 가짜 IP 예시입니다.

## 또 무엇을 할 수 있나요?

| 해 보고 싶은 일 | 누를 버튼과 확인할 내용 |
|---|---|
| [용량을 많이 쓰는 폴더 찾기](evidence/E/space.png) | **용량 많이 쓰는 것 보기**에서 폴더와 확장자별 크기를 확인합니다. |
| [같은 파일 찾기](evidence/E/duplicates.png) | **똑같은 파일 찾기**로 파일의 주 데이터를 끝까지 대조하고 **정리 계획 보기**에서 예상 용량을 확인합니다. |
| [다른 버전의 교재 비교](evidence/E/numbers.png) | **문서 비교**로 문단과 표의 변화를 살핍니다. 본문만 일치해도 그림이나 첨부가 다를 수 있습니다. |
| [두 MP3 비교하기](evidence/E/recording.png) | **음악 비교**로 태그와 음원 차이를 봅니다. 음향 지문을 켜면 다시 인코딩한 녹음 후보도 찾습니다. |
| [첫 화면만 같은 강의 구별](evidence/E/opening.png) | **영상 비교**로 길이와 12곳의 장면을 확인합니다. 표본 사이의 변화는 놓칠 수 있습니다. |

비슷한 그림이나 영상, 음악과 본문만 같은 문서는 유사하다는 이유로 정리 후보에 넣지 않습니다.

## 공통 형식과 한계

- 선택한 로컬 폴더만 검사합니다. 창을 닫으면 검색용 색인이 사라집니다. 경로를 직접 복사하면 클립보드에 남을 수 있습니다.
- HWPX, DOCX, 일부 PDF와 HWP 5.x에서 본문을 찾습니다. 한컴 저장 기록이 있는 공개 자료는 **HWP 1건과 HWPX 1건**에서만 확인했습니다. 스캔한 그림 속 글자는 검색하지 않습니다.
- 그림은 PNG와 JPEG를 지원합니다. 영상은 **일반 H.264 MP4, 파일당 64MiB 이하, 1초부터 최대 1시간**까지입니다. 미디어 기능과 파일 구조에 따라 읽지 못할 수 있습니다.
- **NOT RUN** 항목에는 Windows 10, 실기 전 배율과 한글 입력기 타이핑, 장시간 실강의, 별도 볼륨 이관이 있습니다. [전체 시험표](docs/history/REPORT.md)에서 실제 시험과 모의 시험을 구분했습니다.

[변경 기록](CHANGELOG.md) · [로드맵](ROADMAP.md) · [개발 기록](docs/history/STATUS.md) · [개발자용 빌드와 시험](docs/history/BUILD08.md)

자체 코드는 [Apache-2.0](LICENSE)을 따릅니다. [외부 코드 고지](NOTICE.txt)와 [Windows 구성 요소 안내](evidence/E/engine.md)를 참고하세요.

본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.
