"""독립 채점. 입력은 파일 이름 두 개씩, 관련도 내림차순의 탭 구분 행."""
from pathlib import Path
import sys

def score(predictions, photos):
    suf = 'jpg' if photos else 'txt'
    variants = ('q','small') if photos else ('change','shuffle','renamed')
    total = 100 if photos else 30
    queries = {f'{n}-a.{suf}': {f'{n}-{v}.'+('jpg' if photos else 'md') for v in variants}
               for n in range(1,total+1)}
    got = {a: [] for a in queries}
    for a,b in predictions:
        for x,y in [(a,b),(b,a)]:
            if x in got and y not in got[x]:
                if photos and y.split('-')[-1] not in ('q.jpg','small.jpg','other.jpg','screen.jpg','blank.jpg'):
                    continue  # 복사·편집·연속·회전은 별도 관계
                got[x].append(y)
    tp = sum(len(set(got[x]) & queries[x]) for x in got)
    fp = sum(map(len,got.values())) - tp
    fn = len(variants)*total-tp
    print(suf,'TP FP FN',tp,fp,fn,'precision',tp/(tp+fp) if tp+fp else None,
          'recall',tp/(tp+fn),'hit@5',sum(bool(set(got[x][:5]) & queries[x]) for x in got), '/', total)

if __name__ == '__main__':
    pairs=[line.split('\t') for line in Path(sys.argv[1]).read_text(encoding='utf8').splitlines()]
    for mode in (True,False):
        score(pairs,mode)

    print('독립 화면끼리 잘못 연결한 쌍',sum(a.endswith(('-other.jpg','-blank.jpg','-screen.jpg')) and
          b.endswith(('-other.jpg','-blank.jpg','-screen.jpg')) for a,b in pairs))
    for suffix in ['copy','next','turn','edit']:
        print('원본과 연결된 변형',suffix,sum(tuple(sorted((a,b)))==tuple(sorted((a.split('-')[0]+'-a.jpg',a.split('-')[0]+'-'+suffix+'.jpg'))) for a,b in pairs),'/ 100')
