"""사람의 선택 시간을 재현하지 않는다. 같은 목록의 파일 작업량과 확인 비용을 분리한다."""
from pathlib import Path
from time import perf_counter
from drawer_truth import lesson, revise, verify
from collections08 import snapshot

src,out,expected=lesson()
for n in (1,2):
    if n==2:
        expected=revise(src,expected)
    before=snapshot(src)
    names=set(k.as_posix() for k in before)
    # 원 폴더의 15개 중 빠진 그림을 모르고 해설을 포함한 출발 상태
    initial=names-{"03/필요.png"}
    if n==2:
        initial.remove("04/숙제.txt")
    assert len(initial-set(expected))==len(set(expected)-initial)==1
    for strategy in ("폴더별 수작업 모의","기존 08 선택 후 파일 복사 모의"):
        dest=out/f'{strategy} {n}'
        dest.mkdir()
        copied=0
        start=perf_counter()
        for key in sorted(expected):
            path=dest/'자료01'/key
            path.parent.mkdir(exist_ok=True,parents=True)
            with path.open('xb') as f:
                copied+=f.write((src/key).read_bytes())
        mid=perf_counter()
        verify(dest,expected)
        print(strategy,n,'수동 지정 경로',len(expected),'초기 오포함 1 누락 1 · 정답 적용 후 모두 0',
              '복사 B',copied,'사본 대조 B',copied,'임시 B 0',
              '파일 작업·대조 ms',round((mid-start)*1000,3),round((perf_counter()-mid)*1000,3))
    assert before==snapshot(src)
