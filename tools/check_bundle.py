"""원래 Finder.bundle의 객체와 지정한 파일을 읽기 전용으로 비교한다."""
import hashlib,zlib,struct
from pathlib import Path
header,pack=Path('Finder.bundle').read_bytes().split(b'\n\n',1)
assert header.startswith(b'# v2 git bundle') and pack[:4]==b'PACK'
assert hashlib.sha1(pack[:-20]).digest()==pack[-20:]
objs={}
p=12
for _ in range(struct.unpack('>I',pack[8:12])[0]):
    x=pack[p];p+=1
    tag=[None,b'commit',b'tree',b'blob'][x>>4&7]
    size=x&15;shift=4
    while x&128:
        x=pack[p];p+=1;size|=(x&127)<<shift;shift+=7
    d=zlib.decompressobj()
    data=d.decompress(pack[p:]);p=len(pack)-len(d.unused_data)
    assert len(data)==size
    objs[hashlib.sha1(tag+b' '+str(size).encode()+b'\0'+data).hexdigest()]=data
assert p==len(pack)-20
head=header.splitlines()[1].split()[0].decode()
cur=head;commits=[]
while cur:
    obj=objs[cur].decode();commits.append(cur)
    print(cur,obj.splitlines()[-1])
    cur=next((l[7:] for l in obj.splitlines() if l.startswith('parent ')),None)
assert len(commits)==5
def walk(oid,path):
    data=objs[oid]
    while data:
        part,rest=data.split(b'\0',1);mode,name=part.split(b' ',1)
        f=path/name.decode();sha=rest[:20].hex();data=rest[20:]
        if mode==b'40000':yield from walk(sha,f)
        else:yield f,objs[sha]
pairs=list(walk(objs[head].splitlines()[0].split()[1].decode(),Path('.')))
changed=[str(f) for f,b in pairs if not f.is_file() or f.read_bytes()!=b]
print(len(pairs),'개 중 변경',len(changed),changed)

