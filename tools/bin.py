"""휴지통에서 시험으로 만든 파일만 찾아 되찾는다. 다른 것은 세지도 적지도 않는다. 비우지 않는다."""
import subprocess, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
PS = r'''
$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8
$tops=$args; $s=New-Object -ComObject Shell.Application; $n=0
foreach($i in @($s.Namespace(10).Items())){
  $from=[string]$i.ExtendedProperty('System.Recycle.DeletedFrom')
  foreach($t in $tops){ if(($from+'\').StartsWith($t+'\',[StringComparison]::OrdinalIgnoreCase)){
    $name=[string]$i.Name; $e=[IO.Path]::GetExtension($i.Path)
    if($e -and -not $name.EndsWith($e,[StringComparison]::OrdinalIgnoreCase)){ $name+=$e }
    $to=Join-Path $from $name; $n++
    if(Test-Path -LiteralPath $to){ Write-Output "자리 있음`t$to"; break }
    $i.InvokeVerb('undelete')
    for($k=0; $k -lt 50 -and -not (Test-Path -LiteralPath $to); $k++){ Start-Sleep -Milliseconds 100 }
    if(Test-Path -LiteralPath $to){ Write-Output "되찾음`t$to" } else { Write-Output "못 찾음`t$to" }
    break } }
}
Write-Output "시험 파일 $n"
'''
def back(*tops):
    """tops 아래에서 지운 것만 제자리로. 저장소 안의 시험 폴더만 받는다."""
    tops = [Path(t).resolve() for t in tops]
    for t in tops: assert t == ROOT/"lab" or ROOT/"lab" in t.parents, t
    f = ROOT/'lab/bin.ps1'; f.write_text(PS, encoding='utf-8-sig')
    r = subprocess.run(['powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', str(f), *map(str, tops)], capture_output=True, encoding='utf8')
    assert r.returncode == 0, r.stderr
    return r.stdout.split('\n')
if __name__ == '__main__': print('\n'.join(back(*sys.argv[1:])))
