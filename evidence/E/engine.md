# 그림과 영상에 쓴 Windows 기능

[Windows Imaging Component](https://learn.microsoft.com/en-us/windows/desktop/wic/native-wic-codecs)로 PNG와 JPEG를 읽습니다. 영상은 [Media Foundation의 기본 지원 형식](https://learn.microsoft.com/en-us/windows/win32/medfound/supported-media-formats-in-media-foundation) 가운데 일반 MP4와 [H.264 디코더](https://learn.microsoft.com/en-us/windows/desktop/medfound/h-264-video-decoder)의 NV12 출력을 사용합니다. 직접 만든 시험 슬라이드만 GDI+로 그려 시스템 인코더에 넣었습니다. 시험 도구는 배포하지 않습니다.

개발 전 확인한 Windows 11 시스템 파일입니다. 단위는 바이트입니다. 아래는 설치된 구성 요소 일부의 디스크 크기입니다. 실행 중 메모리나 전체 코덱의 설치 비용과는 다릅니다.

| 구성 요소 | 파일 버전 | 설치된 크기 |
|---|---|---:|
| WindowsCodecs.dll | 10.0.26100.10248 | 2,408,336 |
| mfplat.dll | 10.0.26100.9949 | 2,324,944 |
| mfreadwrite.dll | 10.0.26100.10068 | 895,256 |
| msmpeg2vdec.dll | 10.0.26100.10248 | 2,529,208 |

시스템 구성 요소의 사용에는 해당 Windows 라이선스가 적용됩니다. [Microsoft Windows 11 사용 조건 예시](https://www.microsoft.com/content/dam/microsoft/usetm/documents/windows/11/oem-%28pre-installed%29/UseTerms_OEM_Windows_11_English.pdf)를 확인했습니다. PC의 개별 계약 유형을 조사하지 않았습니다. DLL, 코덱과 글꼴은 설치하거나 재배포하지 않습니다. 배포 파일에 Windows 엔진 자체를 더한 크기는 0 B입니다. 자체 연결 코드와 비교 모듈은 Apache-2.0입니다.

| 종류 | EXE 크기 | ZIP 크기 |
|---|---:|---:|
| 영상 제외판 | 1,048,064 | 581,413 |
| 영상 포함판 | 1,058,304 | 586,890 |

같은 지문 기능을 넣고 영상 모듈만 바꾸면 실행 파일이 10,240 B 커집니다. 일반 검색 시작 시 Media Foundation을 로드하지 않습니다. [배포본의 의존성](imports.txt)과 별도 빌드에서 확인했습니다. Windows 자체의 미디어 기능을 제거하는 시험은 하지 않았습니다. MP3 해독도 해당 Windows 기능을 사용합니다.
