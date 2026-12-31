# 공개 시험 문서와 결과

[edwardkim/rhwp](https://github.com/edwardkim/rhwp)의 [MIT 고지](https://github.com/edwardkim/rhwp/blob/main/LICENSE)와 시험 입력 제작 기록을 확인했다. Copyright (c) 2025-2026 Edward Kim. GitHub에서 읽은 바이트는 저장소 밖 임시 파일을 거쳐 표준 입력으로만 전달하고 임시 파일은 매번 삭제했다. Git blob ID를 대조했다. 문서나 본문을 배포하지 않는다. 한컴 저장 여부의 근거는 공개 제작 기록이며 직접 한글 프로그램을 실행하지 않았다.

| 파일 | 결과 | SHA-256 |
|---|---|---|
| [width-top.hwp](https://github.com/edwardkim/rhwp/tree/main/samples/stored-nested-content-flow) · [한컴 재저장 기록](https://github.com/edwardkim/rhwp/tree/main/tests/fixtures/pr7200_hancom_recomposed) | PASS · 압축 끝의 검사값과 길이를 검증하도록 고친 뒤 구역 1개, 앞 문단의 영어 본문 추출 | 335e54e427a2aa5c8f8c4f5cbc32c37c591553aabd65ec1d984a1561e4317857 |
| [02-both.hwpx](https://github.com/edwardkim/rhwp/tree/main/samples/pr9071/issue9046/hancom) · [한컴 저장 기록](https://github.com/edwardkim/rhwp/tree/main/samples/pr9071/master-frame-controls) | PASS · 구역 1개, 첫 쪽의 영문과 숫자, 첨부 지문 1개 | 2f4fdab29a9b4edae67d22d26a84f79ec78ef0cc4fddd5e71af716bdd52fe2d9 |
| [overlay-top.hwpx](https://github.com/edwardkim/rhwp/tree/main/samples/stored-nested-content-flow) · 합성, 한컴 저장 미확인 | FAIL · 머리말 XML의 object 요소에서 외부 참조 또는 실행 요소로 보수적으로 거절 | b2f8069202597e006e0cc2dacb17f89f9c95db6a718ac65669ef634bc002a5a4 |

검사 범위는 추출기다. 표 위치나 실제 인쇄 모양 일치는 검사하지 않았다.
