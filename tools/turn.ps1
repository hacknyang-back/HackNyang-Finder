# 이 PC의 다른 작업과 무거운 시험이 겹치지 않게 차례를 기다린다. 예) tools\turn.ps1 python tools\bench.py
$ErrorActionPreference = 'Stop'
$command = $args[0]
$rest = @($args | Select-Object -Skip 1)
$mutex = New-Object System.Threading.Mutex($false, 'Local\HackNyang-Bench-Exclusive-v1')
$held = $false
try {
    $until = (Get-Date).AddMinutes(10)
    while (!$held) {
        try { $held = $mutex.WaitOne(15000) } catch [System.Threading.AbandonedMutexException] { $held = $true }
        if (!$held -and (Get-Date) -gt $until) { Write-Output '10분 넘게 차례가 오지 않음'; exit 75 }
    }
    & $command @rest
    exit $LASTEXITCODE
} finally {
    if ($held) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
