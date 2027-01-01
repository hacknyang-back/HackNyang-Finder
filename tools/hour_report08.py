"""연속 시험 로그를 다시 집계한다. 서로 다른 회차를 합치지 않는다."""
from ast import literal_eval
from pathlib import Path
from statistics import mean
import sys

lines=Path(sys.argv[1]).read_text(encoding="utf8").splitlines()
def group(key):
    return [s for s in lines if s.startswith(key+" ")]
def samples(key):
    return [literal_eval(s[s.index("{"):]) for s in group(key) if "{" in s]

idle=group("유휴")
assert len(idle)==3 and min(float(s.split()[2]) for s in idle)>=60
cpu=mean(float(s.split()[3]) for s in idle)
print("CPU 전체 평균 %",cpu)
assert len(group("반복"))==10 and group("반복")[-1].split()[1]=="100"
for key in ("유휴","반복","대량","관측"):
    values=samples(key)
    if not values:
        continue
    print(key,len(values))
    for name in ("private_ws","working","private","handles","gdi","user","threads","children"):
        xs=[v[name] for v in values]
        print(name,"최소·최대·첫·끝",min(xs),max(xs),xs[0],xs[-1])
    if key!="대량":
        assert not any(s["children"] for s in values)
assert len(group("대량 완료"))==1 and "32000/32000" in group("대량 완료")[0]
assert lines.count("대량 캡처 성공")==1 and not group("대량 캡처 실패")
assert group("관측") and float(group("관측")[-1].split()[1])>=3600
assert "원본 변동 0" in "\n".join(lines)
for prefix in ("JPEG","32천","분석 취소","자식 0","32000개","대량 완료","원본 변동"):
    for line in group(prefix):
        print(line.split("{")[0])
print("최종 관측",group("관측")[-1].split("{")[0])
