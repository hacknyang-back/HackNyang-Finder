# 배치 설정을 잘못 거절한 HWPX

[공개 입력의 출처와 제작 기록](https://github.com/edwardkim/rhwp/tree/main/samples/stored-nested-content-flow) · [MIT 고지](https://github.com/edwardkim/rhwp/blob/main/LICENSE) · [C2 당시 결과](../C2/compatibility.md)

- 대상은 edwardkim/rhwp의 합성 문서 `samples/stored-nested-content-flow/overlay-top.hwpx`입니다. 한컴에서 저장했는지는 확인되지 않았습니다. 파일 크기는 7,332 B, SHA-256은 `b2f8069202597e006e0cc2dacb17f89f9c95db6a718ac65669ef634bc002a5a4`입니다.
- C2의 추출기는 요소의 마지막 이름만 보고 `object`를 모두 막았습니다. 실제 요소는 Contents/header.xml에서 한글 머리말 이름공간에 속한 head → compatibleDocument → layoutCompatibility → object였습니다. 내용이나 연결할 주소가 없습니다. 이번 실패의 원인은 검색냥에 있었습니다.
- E는 경로, 이름공간, 부모와 자식 관계를 확인합니다. 이 자리에서만 속성과 내용이 없는 설정을 받아들입니다. 실행·접속·문서 수정은 하지 않습니다.
- 최종 배포 EXE에 원래 파일의 바이트를 표준 입력으로 보내 재검사했습니다. **PASS**. 응답 439 B, 부분 추출 아님, 구역 1개, 표 셀 3개, 본문 확인. 외부 파일은 저장소 밖 임시 공간에서만 사용한 뒤 지웠습니다.
- [자체 제작 시험](parser.txt)에서 정상 설정 1건과 속성·내용·다른 이름공간·자식이 있는 개체, 본문에 넣은 개체 5건을 구별했습니다. 후자 5건은 계속 거부했습니다.
