# 검색냥 08 작업 서랍 개발 기록

## 출발 기준과 사전 판정

- 07 감사 cbadbede16a8ae91daf7d30856b8343bd6e88241 이후 16개 커밋, 제품 e7cfeb76ebd9f83dfba6102577adb6f8c612cadb와 기록 08312272075f44ded65e5d38a7d96ef3f3faa3c0을 유지한다. 이전 TXT는 확인하지 못해 현재 설계와 미리보기, 후속 지시 및 이력으로 검증한다.
- [Cajonera](https://github.com/javicordero/cajonera/blob/main/docs/features.md)의 폴더 사이 선택 유지와 [Lightroom Classic](https://helpx.adobe.com/lightroom-classic/desktop/organize-photos-in-lightroom-classic/photo-collections.html)의 분류를 함께 검토했다. 동적 모음에서 오늘 필요한 파일만 고정한다. 경로를 기준으로 중복 담기를 막고 같은 바이트라도 교재가 다른 경로로 참조하면 모두 보존한다.
- tools/drawer_truth.py가 제공하는 15개 합성 자료에서 해설은 직접 강사용 표시, 필요 그림은 미선택으로 시작한다. 해결 후 1판 14개, 두 곳의 같은 이름은 다른 내용이다. 2판에도 14개, 같은 크기·시각으로 바꾼 2개, 추가 1개, 제외 1개, 동일 11개다. 검사기가 직접 지정한 상대 경로와 모든 바이트가 맞아야 한다. 그림과 PDF는 이 시험에서는 경로 검사용 표식이다.
- 중단 지점은 100개 중 1·50·99개 뒤와 완료 기록 직전이다. 중복 생성, 다른 대상 재사용, 원본 변경은 한 건이라도 실패다. 속도는 3개 버전 교차 실행으로 첫 입력 7회와 1만 개 25회, 별도 10만 건 메모리 중앙값을 비교한다. 이전 판정은 CHECK08.md에 보존한다.
