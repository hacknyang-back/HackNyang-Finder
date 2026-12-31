"""직접 만든 입력만 사용한다. 오류는 읽기 실패로 전달되어야 한다."""
import subprocess,struct,sys
from pathlib import Path
from documents import hwpx,archive,docx,pdf

exe=Path(sys.argv[1]).resolve()
total=0
def check(title,data,expected,ext="hwpx"):
    global total
    p=subprocess.run([exe,"--read-document",ext],input=data,capture_output=True,timeout=8,check=True)
    out=p.stdout
    if expected:
        assert out[:1]==b'\0',(title,out[:12])
        reason=out[5:].decode()
        assert expected in reason,(title,reason)
        print("PASS",title,reason)
    else:
        assert out[:1]==b'\1',title
        print("PASS",title)
    total+=1
    return out
def bad(label,key,value,reason):
    d=hwpx();d[key]=value;check(label,archive(d),reason)
xml="Contents/section1.xml"
ok=check("HWPX 순서와 경계",archive(hwpx()),None)
assert ok.index("도커 네트워크".encode())<ok.index(b'\x02\x00\x00\x0080')
assert ok.count(b'\x02\x00\x00\x00tc')==2
check("DOCX 분할 문자열",archive(docx()),None,'docx')
check("PDF 유니코드 매핑",pdf(),None,'pdf')
check("HWP 손상",b'not a compound document',"복합 파일","hwp")
check("손상 ZIP",archive(hwpx())[:-9],"구조")
bad("상위 경로","../outside","test","경로")
bad("드라이브 경로","C:/payload","test","경로")
bad("역슬래시",r"a\..\bad","test","경로")
bad("압축 폭탄 제한","BinData/repeat",b'0'*(2<<20),"제한")
bad("엔티티",xml,'<!DOCTYPE sec [<!ENTITY v SYSTEM "file:///never">]><sec>&v;</sec>',"엔티티")
bad("원격 참조",xml,'<sec><a href="https://example.invalid"/></sec>',"외부 참조")
bad("인코딩된 원격 참조",xml,'<sec><a href="https&#58;//example.invalid"/></sec>',"외부 참조")
bad("잘못된 태그",xml,'<sec><p></sec>',"XML")
bad("깊이 제한",xml,'<sec>'+'<p>'*100+'</p>'*100+'</sec>',"XML")
bad("본문 없음",xml,'<sec/>',"본문")
bad("이름 충돌","contents/section1.xml","x","경로")
bad("매크로","BinData/exec.bin","x","외부")
bad("잘못된 그림 참조",xml,'<sec><p><img binaryItemIDRef="not-found"/></p></sec>',"그림")
ref=hwpx();del ref["BinData/pic.png"]
check("누락 그림",archive(ref),"그림")
check("반복 구역",archive(hwpx(order=('s1','s1'))),"순서")
check("누락 구역",archive(hwpx(order=('s0',))),"구역")
x=docx();x['_rels/.rels']='<Relationships><Relationship TargetMode="External" Target="docs"/></Relationships>'
check("DOCX 외부 관계",archive(x),"외부","docx")
check("PDF 순환 참조",pdf().replace(b'Kids [3',b'Kids [2'),"구조","pdf")
check("PDF 외부 동작",pdf().replace(b'/MediaBox',b'/OpenActX').replace(b'/Parent',b'/Launch'),"외부","pdf")
check("PDF 문자표 누락",pdf().replace(b'/ToUnicode',b'/NoUnicode'),"문자표","pdf")
check("PDF 스캔·텍스트 없음",pdf().replace(b'/Contents',b'/ImagesXX'),"텍스트 없음","pdf")
check("PDF 손상",pdf()[:-12],"구조","pdf")
b=bytearray(archive(hwpx()));b[30+8]^=1
check("ZIP 검사값",b,"검사값")
b=bytearray(archive(hwpx()));b[30]^=1
check("ZIP 헤더 불일치",b,"구조")
header='Contents/header.xml'
template='<q:head xmlns:q="http://www.hancom.co.kr/hwpml/2011/head"><q:compatibleDocument><q:layoutCompatibility>{}</q:layoutCompatibility></q:compatibleDocument></q:head>'
bad('머리말 배치 호환',header,template.format('<q:object/>'),None)
for name,t in [('개체 속성','<q:object href="https://example.invalid"/>'),('개체 내용','<q:object>data</q:object>'),('개체 이름공간','<object/>'),('개체의 자식','<q:object><q:script/></q:object>')]:
    bad(name,header,template.format(t),'외부')
bad('본문 object 거절',xml,template.format('<q:object/>'),'외부')
print("통과",total)

