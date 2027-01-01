"""파일 내 조각 재개 채택 여부를 검토하는 독립 비용 시험. 제품 경로에서는 실행하지 않는다."""
from pathlib import Path
from hashlib import sha256, file_digest
from time import perf_counter
from statistics import median
from tempfile import mkdtemp
import os, shutil

def digest(path):
    with path.open("rb") as f:
        return file_digest(f,"sha256").digest()

def main():
    lab=Path("lab").resolve()
    assert lab.drive.lower()=="c:" and shutil.disk_usage(lab).free>11*2**30
    base=Path(mkdtemp(prefix="fragments-",dir=lab))
    original=base/"original.bin"
    size=32*2**20
    with original.open("xb") as f:
        for i in range(32):
            f.write(bytes([i])*2**20)
    expected=digest(original)
    for split in [2**20,4*2**20]:
        chunks=[]
        with original.open("rb") as f:
            while block:=f.read(split):
                chunks.append(sha256(block).digest())
        print("32 MiB, 조각 B",split,"검증값 추가 B",len(chunks)*32)
        readings=[[],[]]
        for i in range(3):
            # 두 경우 모두 중간 50%까지 작성해 둔 동일한 출발점이다.
            work=Path(mkdtemp(dir=base))
            partial=work/"중단"
            with partial.open("xb") as f, original.open("rb") as src:
                f.write(src.read(size//2))
                f.flush()
                os.fsync(f.fileno())
            for resume in ([0,1] if i%2==0 else [1,0]):
                dest=partial if resume else work/"다시 작성"
                t=perf_counter()
                assert digest(original)==expected
                with original.open('rb') as src, dest.open("r+b" if resume else "xb") as f:
                    if resume:
                        for j in range(len(chunks)//2):
                            assert sha256(f.read(split)).digest()==chunks[j]
                        src.seek(size//2)
                    shutil.copyfileobj(src,f,length=128*1024)
                    f.flush()
                    os.fsync(f.fileno())
                assert digest(dest)==expected
                readings[resume].append(round((perf_counter()-t)*1000,2))
        for mode,times in enumerate(readings):
            print("조각 모의" if mode else "전체 재작성 모의","쓰기 MiB",16 if mode else 32,
                  "읽기 MiB",96,"재개 ms",times,"중앙값",median(times))
    assert digest(original)==expected
if __name__=="__main__":
    main()
