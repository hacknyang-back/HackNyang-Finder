"""M01. 파형, 표지, 태그를 모두 만들어 MP3로 인코딩한다."""
from array import array
from math import sin,tau
from pathlib import Path
import sys,tempfile,subprocess,time
from documents import pixel
import gui as g

def synth(kind):
    pcm=array('h')
    for n in range(44100*9):
        t=n/44100
        k=int(t*4)
        note=[330,550,440,830,660,390,740,490,295,590,370][k%11]
        if kind=='other' or (kind=='intro' and t>3) or (kind=='edit' and 5<t<6):
            note=[200,890,1050,610,250,930,720][k%7]
        if kind=='live':note*=1.05+.04*sin(t*8)
        x=t*tau*note
        v=sin(x)+(.36 if kind!='voice' else 1.55)*sin(x*2)+.17*sin(x*3)
        y=int(2800*v*min(1,(t*4-k)*16))
        pcm.extend((y,y))
    return pcm.tobytes()
def sync(n):return bytes((n>>i)&127 for i in (21,14,7,0))
def tagged(b,name='여름',color=65,version=3):
    def tag(k,v):return k+(sync(len(v)) if version==4 else len(v).to_bytes(4,'big'))+b'\0\0'+v
    body=b''.join(tag(k,(b'\1'+v.encode('utf-16')) if version==3 else b'\3'+v.encode()) for k,v in
        [(b'TIT2',name),(b'TPE1','검색냥'),(b'TALB','연습실'),(b'TRCK','2')])
    body+=tag(b'APIC',b'\0image/png\0\3\0'+pixel(color))
    return b'ID3'+bytes([version,0,0])+sync(len(body))+body+b

def run(exe):
    base=Path(tempfile.mkdtemp(dir='lab')).resolve()
    def encode(pcm,k=128):
        path=base/(str(len(list(base.glob('*.mp3'))))+'.mp3')
        subprocess.run(['lab/make_music.exe',path,str(k)],input=pcm,check=True)
        b=path.read_bytes()
        if b[:3]==b'ID3':
            b=b[10+sum(n<<i for n,i in zip(b[6:10],(21,14,7,0))):]
        assert b[:2]==b'\xff\xfb'
        return b
    pcm=synth('base');original=encode(pcm)
    decoded=subprocess.run([exe,'--read-mp3'],input=original,capture_output=True,check=True).stdout
    values=array('h',decoded)
    assert len(values)>11025*8 and max(values)>2000
    expanded=array('h')
    for a,b in zip(values,values[1:]):
        for i in range(4):
            y=(a*(4-i)+b*i)//4
            expanded.extend((y,y))
    again=encode(expanded.tobytes(),192)
    silence=bytes(len(pcm))
    def pair(label,a,b,expected,shot=None,off=False):
        d=Path(tempfile.mkdtemp(dir=base))
        files={d/'A 원곡.mp3':a,d/'B 비교.mp3':b}
        for path,data in files.items():path.write_bytes(data)
        g.h=0;g.proc=subprocess.Popen([exe],cwd=exe.parent)
        try:
            g.h=g.wait(g.window);g.u.MoveWindow(g.h,0,0,1240,770,True)
            g.put(2,d);g.click(4);g.wait(lambda:g.count()==2 and '완료' in g.get(7))
            assert '꺼짐' in g.get(54)
            if not off:g.click(54)
            g.click(53)
            g.wait(lambda:'정리 후보 제외' in g.get(7) or '읽지 못함' in g.get(7),20)
            result=g.get(7)
            note=g.get(9)
            print(label,result,' '.join(note.splitlines()[1:4]),flush=True)
            assert expected in result,(label,result,note[:150])
            if label=='0.5초 지연':assert '+0.5초' in note
            if label=='태그':assert all(s in note for s in ['제목, 앨범 그림','검색냥','연습실','44100','트랙  2','겨울'])
            if label=='그림':assert '차이 · 앨범 그림' in note
            if shot:g.snap('D/'+shot)
            if label=='무음':
                for n in [55,56,58,59,57]:
                    g.click(n);time.sleep(.12);print(n,g.get(7));assert g.get(7).startswith({55:'A ',56:'B ',58:'A ',59:'B ',57:'재생 중지'}[n])
            g.click(31);g.wait(lambda:'선택 0개' in g.get(7))
            assert not g.count()
            assert all(p.read_bytes()==v for p,v in files.items()) and len(list(d.iterdir()))==2
        finally:
            if g.h:g.u.PostMessageW(g.h,16,0,0)
            try:assert g.proc.wait(6)==0
            except subprocess.TimeoutExpired:g.proc.terminate();raise
    a=tagged(original)
    pair('태그',a,tagged(original,'겨울',143,4),'오디오 데이터 일치','tags',True)
    pair('그림',a,tagged(original,color=50),'태그 다름')
    pair('태그 누락',a,original,'태그 다름')
    pair('지문 끔',a,again,'지문 꺼짐',off=True)
    pair('실제 재인코딩',a,tagged(again),'같은 녹음 후보','recording')
    pair('0.5초 지연',a,encode(bytes(88200)+pcm,160),'같은 녹음 후보')
    for name,kind in [('다른 녹음','other'),('공통 도입부','intro'),('라이브 모의','live'),('편집판','edit'),('다른 음색 모의','voice')]:
        pair(name,a,tagged(encode(synth(kind))),'다른 녹음','different' if kind=='intro' else None)
    pair('재생 길이',a,encode(pcm[:len(pcm)//2]),'다른 녹음')
    boosted=array('h',(2*y for y in array('h',pcm)))
    pair('리마스터 모의',a,encode(boosted.tobytes()),'같은 녹음 후보')
    pair('무음',encode(silence),encode(silence,192),'판단 보류','silence')
    pair('잘린 프레임',a,original[:-1],'읽지 못함')
    pair('잘못된 태그 크기',a,b'ID3\x04\0\0\x7f\x7f\x7f\x7f'+original,'읽지 못함')
    print('모든 쌍 정리 선택 0개 · 파일명과 바이트 보존')
if __name__=='__main__':run(Path(sys.argv[1]).resolve())
