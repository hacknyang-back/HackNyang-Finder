"""서랍 외부 정답. 앱의 참조 해석·해시·판본 목록은 정답 생성에 쓰지 않는다."""
import hashlib
import os
import tempfile
from pathlib import Path


def lesson():
    base = Path(tempfile.mkdtemp(prefix="class-", dir="lab")).resolve()
    src, out = base / "교재", base / "수업"
    out.mkdir()
    files = {
        "03/index.html": '<img src="draw/a.png"><a href="실습.md">8080</a>',
        "03/실습.md": "![권한](필요.png)\n[예제](go.sh)",
        "03/draw/a.png": "A",
        "04/draw/a.png": "B",
        "03/필요.png": "C",
        "03/go.sh": "echo lesson",
        "04/설명.pdf": "%PDF-1.7\n%%EOF",
        "04/숙제.txt": "과제",
        "04/해설.txt": "학생 제외",
        **{f"03/자료{i}.txt": str(i) for i in range(6)},
    }
    for name, value in files.items():
        p = src / name
        p.parent.mkdir(exist_ok=True, parents=True)
        p.write_bytes(value.encode())
    return src, out, {k: v.encode() for k, v in files.items() if k != "04/해설.txt"}


def revise(src, expected):
    expected = expected.copy()
    for key, old, new in [("03/index.html", b"8080", b"8081"), ("03/draw/a.png", b"A", b"D")]:
        p = src / key
        t = p.stat()
        expected[key] = expected[key].replace(old, new)
        p.write_bytes(expected[key])
        os.utime(p, ns=(t.st_atime_ns, t.st_mtime_ns))
    del expected["04/숙제.txt"]
    (src / "04/신규.txt").write_bytes(b"new")
    expected["04/신규.txt"] = b"new"
    return expected


def verify(folder, expected):
    found = {p.relative_to(folder).as_posix(): p.read_bytes()
             for p in folder.rglob("*") if p.is_file()}
    assert found == {"자료01/" + k: v for k, v in expected.items()}, found.keys()
    return {k: hashlib.sha256(v).hexdigest() for k, v in found.items()}
