"""승인된 변환 엔진 없이 v1 요청을 검증하는 독립 도구. 제품이나 PATH의 CLI를 실행하지 않는다."""
from pathlib import Path
import hashlib, json, os, subprocess, sys, tempfile, threading, time, uuid

LIMIT=65536

def unique(pairs):
    values=dict(pairs)
    if len(values)!=len(pairs):
        raise ValueError('중복 키')
    return values

def verify(raw,code,request,allowed):
    started=False
    files=[]
    terminal=None
    for line in raw.decode('utf8').splitlines():
        packet=json.loads(line,object_pairs_hook=unique)
        if terminal or packet['id']!=request['id'] or type(packet['version']) is not int or packet['version']!=1:
            raise ValueError('세대 또는 종료 순서')
        kind=packet['event']
        if kind=='started' and request['op']=='convert' and not started:
            started=True
        elif kind=='committed' and started:
            if files or packet['file']!=str(allowed) or packet['count']!=1:
                raise ValueError('확정 경로나 순서')
            files.append(packet['file'])
        elif kind in ('ok','error'):
            if packet['files']!=files or (code==0)!=(kind=='ok'):
                raise ValueError('종료 불일치')
            if kind=='ok' and request['op']=='convert' and not files:
                raise ValueError('저장 누락')
            terminal='ok' if kind=='ok' else packet['code']
            if terminal not in ('ok','INVALID_REQUEST','PREFLIGHT','CONVERSION','PARTIAL','CANCELLED'):
                raise ValueError('알 수 없는 오류')
        else:
            raise ValueError('이벤트 순서')
    if not terminal:
        raise ValueError('최종 응답 누락')
    if files and (not allowed.is_file() or allowed.is_symlink() or allowed.stat().st_nlink!=1):
        raise ValueError('실제 사본 누락')
    return terminal,files

def invoke(request,case,output):
    # 명령줄은 이 시험 스크립트와 고정된 모의 사례로만 구성한다.
    command=[str(Path(sys.executable).resolve()),'-I','-X','utf8',str(Path(__file__).resolve()),'mock',case]
    with subprocess.Popen(command,cwd=output.parent,stdin=-1,stdout=-1,stderr=-1) as proc:
        data=[b'',b'']
        def read(stream,k):
            while part:=stream.read(4096):
                data[k]+=part
                if len(data[k])>LIMIT:
                    proc.kill()
                    break
        threads=[threading.Thread(target=read,args=(s,k)) for k,s in enumerate((proc.stdout,proc.stderr))]
        for t in threads:t.start()
        try:
            proc.stdin.write(json.dumps(request).encode()+b'\n')
            proc.stdin.flush()
            if case=='cancel':
                proc.stdin.write(b'\n')
                proc.stdin.flush()
            proc.stdin.close()
            proc.wait(timeout=2)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
            raise ValueError('시간 초과') from None
        finally:
            for t in threads:t.join(2)
        if max(map(len,data))>LIMIT or any(t.is_alive() for t in threads):
            raise ValueError('응답 한도')
        return verify(data[0],proc.returncode,request,output)

def mock(case):
    r=json.loads(sys.stdin.readline())
    def send(event,**kwargs):
        print(json.dumps(dict(version=1,id=r['id'],event=event,**kwargs)),flush=True)
    if case=='wrong':r['id']='old'
    if case=='hung':time.sleep(12)
    if case=='malformed':print('{');return
    if case=='huge':sys.stderr.write('a'*(LIMIT+1));return
    if r['op']=='preflight':
        send('ok',files=[])
        return
    send('started')
    if case=='cancel':
        assert sys.stdin.readline()=='\n'
        send('error',files=[],code='CANCELLED')
        sys.exit(1)
    if case=='failed':
        send('error',files=[],code='CONVERSION')
        sys.exit(1)
    path=Path.cwd()/'copy.jpg'
    if case=='outside':
        send('committed',file=str(path.parent.parent/'copy.jpg'),count=1)
        return
    with path.open('xb') as f:
        f.write(b'mock output only')
    send('committed',file=str(path),count=1)
    if case=='duplicate':send('committed',file=str(path),count=2)
    if case=='partial':
        send('error',files=[str(path)],code='PARTIAL')
        sys.exit(1)
    send('ok',files=[str(path)])
    if case=='exit':sys.exit(1)

def test():
    base=Path(tempfile.mkdtemp(dir='lab')).resolve()
    src=base/'input.png'
    src.write_bytes(b'synthetic input')
    before=hashlib.sha256(src.read_bytes()).digest()
    for case in ['check','done','failed','partial','cancel','wrong','hung','malformed','huge','outside','duplicate','exit']:
        folder=base/case
        folder.mkdir()
        job=dict(inputs=[str(src)],dir=str(folder),to='jpg',longest=1024,keep_exif=False)
        request=dict(version=1,id=uuid.uuid4().hex,op='preflight' if case=='check' else 'convert',job=job)
        expected={'check':'ok','done':'ok','failed':'CONVERSION','partial':'PARTIAL','cancel':'CANCELLED'}
        try:
            status,files=invoke(request,case,folder/'copy.jpg')
            assert status==expected[case]
            assert bool(files)==(case in ['done','partial'])
            print(case,status,len(files))
        except ValueError as error:
            assert case not in expected
            print(case,'거부',error)
        assert hashlib.sha256(src.read_bytes()).digest()==before
    assert not (base/'copy.jpg').exists()

if __name__=='__main__':
    if len(sys.argv)==3 and sys.argv[1]=='mock':
        mock(sys.argv[2])
    else:
        test()
