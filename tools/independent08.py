"""합성 장면 전체의 전후 무결성과 원장면 외 변형 사이의 직접 제안도 확인한다."""
import hashlib, json, sys
from itertools import combinations
from pathlib import Path

def observe():
    root=Path(Path('lab/corpus').read_text().strip())
    assert root.parent==Path('lab').resolve() and root.name.startswith('scenes-')
    assert not root.is_junction() and not root.is_symlink()
    data={}
    for p in root.iterdir():
        assert p.is_file() and not p.is_symlink() and not p.stat().st_file_attributes & 1024
        s=p.stat()
        data[p.name]=[s.st_size,s.st_mtime_ns,s.st_file_attributes,hashlib.sha256(p.read_bytes()).hexdigest()]
    assert len(data)==1123
    return data

def cohort(pairs, names, group, variants):
    expected=set()
    for i in range(1,group+1):
        files=[f'{i}-{variant}' for variant in variants]
        assert set(files)<=names
        expected.update(tuple(sorted(x)) for x in combinations(files,2))
    got={p for p in pairs if p[0].endswith('.jpg')==variants[0].endswith('.jpg') and not p[0].startswith('large-') and not p[1].startswith('large-')}
    print('계열 내 모든 조합',variants[0],'예상',len(expected),'직접 제안',len(expected&got),
          '다른 계열 또는 오답군',len(got-expected),'제안 누락',len(expected-got))
    for pair in sorted(expected^got)[:4]:
        print('누락' if pair in expected else '예상 밖',pair)

if __name__=='__main__':
    before=Path('lab/ground08.json')
    data=observe()
    if sys.argv[1]=='before':
        with before.open('x',encoding='utf8') as file:
            json.dump(data,file)
        print('1123개 등록 · 바이트',sum(x[0] for x in data.values()))
    else:
        assert data==json.loads(before.read_text(encoding='utf8'))
        names=set(data)
        print('경로·수량·크기·수정 시각·속성·해시 변동 0')
        for n in range(1,101):
            assert data[f'{n}-a.jpg'][3]==data[f'{n}-copy.jpg'][3]
        pairs=[tuple(sorted(row.split('\t'))) for row in Path('lab/pairs.tsv').read_text(encoding='utf8').splitlines()]
        assert len(pairs)==len(set(pairs))
        assert all(a in names and b in names and a!=b for a,b in pairs)
        cohort(pairs,names,100,[f'{s}.jpg' for s in ['a','copy','q','small','edit','next','turn']])
        cohort(pairs,names,30,['a.txt','renamed.md','shuffle.md','change.md'])
        rejected={f'{n}-{s}.jpg' for n in range(1,101) for s in ['screen','blank','other']}
        print('오답군에서 연결된 파일',len({x for pair in pairs for x in pair}&rejected),'/300')
        print('대형 표본이 포함된 쌍',sum(any(x.startswith('large-') for x in pair) for pair in pairs))
