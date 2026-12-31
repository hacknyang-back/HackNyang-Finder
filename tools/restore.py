import gui as ui
from pathlib import Path
import subprocess,sys,hashlib,re,ctypes as C
def stamp(f):
    st=f.stat()
    return (hashlib.sha256(f.read_bytes()).hexdigest(),st.st_size,st.st_mtime_ns,st.st_ctime_ns,st.st_ino,st.st_file_attributes)
with subprocess.Popen([sys.argv[1],'--exact','vault::witness','--ignored','--nocapture'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,encoding='utf8') as proc:
    ui.proc=proc
    ui.h=0
    try:
        for expected in ['BEFORE','STORED','RESTORED']:
            for line in proc.stdout:
                if line.startswith('CHECK '):break
            else:raise RuntimeError('시험 중단')
            _,name,folder=line.split()
            assert name==expected and re.fullmatch(r'vault-\d+-\d+',folder)
            root=Path('lab')/folder;keep=root/'safe/master.txt';source=root/'work/copy.txt';dest=root/'.finder-vault/saved.txt'
            if name=='BEFORE':
                original=stamp(source);master=stamp(keep)
                assert master[0]==original[0] and master[4]!=original[4]
            assert stamp(keep)==master
            assert source.exists()==(name!='STORED') and dest.exists()==(name=='STORED')
            assert stamp(dest if name=='STORED' else source)==original
            print(name,original[0],original[1],'B')
            proc.stdin.write('NEXT\n');proc.stdin.flush()
        def dialog():
            h=ui.u.FindWindowW('#32770','검색냥  /  시험 자료 복원 결과')
            pid=ui.W.DWORD()
            if h:ui.u.GetWindowThreadProcessId(h,C.byref(pid))
            if h and pid.value==proc.pid:return h
        ui.h=ui.wait(dialog)
        ui.snap('restore',mask=False)
        ui.u.SendMessageW(ui.h,16,0,0)
        assert proc.wait(timeout=5)==0
    finally:
        if proc.poll() is None:proc.terminate()

