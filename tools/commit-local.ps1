# HackNyang-Finder 루트에서 사용자가 직접 실행합니다. 원격 작업과 작업 파일 변경은 없습니다.
& {
    $ErrorActionPreference = 'Stop'
    $root = (Get-Location).Path
    $tip = '158dcdadf2b3f4a5e0a6561a283f8c89aeddd185'
    function Invoke-FinderLocalGit {
        & git @args
        if ($LASTEXITCODE -ne 0) { throw "Git 오류 $LASTEXITCODE" }
    }
    if ((Split-Path $root -Leaf) -ne 'HackNyang-Finder' -or
        (Resolve-Path (Invoke-FinderLocalGit rev-parse --show-toplevel)).Path -ne $root -or
        (Invoke-FinderLocalGit symbolic-ref HEAD) -ne 'refs/heads/main' -or
        $env:GIT_DIR -or $env:GIT_INDEX_FILE -or $env:GIT_WORK_TREE) { throw '작업 경로와 main을 확인하세요.' }
    if ((Get-FileHash -LiteralPath .\Finder.bundle -Algorithm SHA256).Hash -ne 'B1C230DD6A86F28F9828B1C66B5FA02C103E587B371A9C01C72E56F5C1CF131D') {
        throw '기존 번들과 다릅니다.'
    }
    $gitDir = Invoke-FinderLocalGit rev-parse --absolute-git-dir
    $stages = @(
        @{ dir='lab\history-C'; version='0.2.0-preview.1'; title='06 문서 본문 검색과 비교, B2와 체크포인트 C 검증' },
        @{ dir='lab\history-C2'; version='0.2.0-preview.2'; title='C2 파일명 재검색 대기 단축과 한컴 압축 스트림 검사' },
        @{ dir='.'; version='0.3.0-preview.1'; title='05 MP3 프레임과 선택 음향 지문 비교, 체크포인트 D 검증' }
    )
    foreach ($s in $stages) {
        $s.path = (Resolve-Path -LiteralPath $s.dir).Path
        if (!(Select-String -LiteralPath (Join-Path $s.path Cargo.toml) -SimpleMatch ('version = "'+$s.version+'"'))) { throw '단계별 소스 버전을 확인하세요.' }
    }
    $head = git rev-parse --verify -q HEAD
    if (!$head) {
        if ((Invoke-FinderLocalGit for-each-ref) -or (Invoke-FinderLocalGit ls-files)) { throw '기존 참조 또는 인덱스가 있습니다.' }
        Invoke-FinderLocalGit bundle verify Finder.bundle
        Invoke-FinderLocalGit bundle unbundle Finder.bundle
        Invoke-FinderLocalGit update-ref refs/heads/main $tip ('0'*40)
        Invoke-FinderLocalGit read-tree HEAD
    }
    Invoke-FinderLocalGit merge-base --is-ancestor $tip HEAD
    if ((Invoke-FinderLocalGit rev-list --count $tip) -ne '5') { throw '기존 이력 불일치' }
    if (Invoke-FinderLocalGit diff --cached --name-only) { throw '먼저 기존 스테이징 내용을 확인하세요.' }
    $past = @(Invoke-FinderLocalGit log --reverse --format=%s "$tip..HEAD")
    for ($i=0; $i -lt $past.Count; $i++) {
        if ($i -ge $stages.Count -or $past[$i] -ne $stages[$i].title) { throw '다른 커밋이 있어 변경하지 않습니다.' }
    }
    Invoke-FinderLocalGit config --local user.name 'hacknyang-back'
    Invoke-FinderLocalGit config --local user.email '365380614+hacknyang-back@users.noreply.github.com'
    $paths = @('.cargo/config.toml','.gitignore','AGENTS.md','Cargo.lock','Cargo.toml','LICENSE','NOTICE.txt','README.md','REPORT.md','START.md','STATUS.md','app.manifest','build.rs','src','tools','evidence')
    for ($i=$past.Count; $i -lt $stages.Count; $i++) {
        $s = $stages[$i]
        $tree = $s.path
        Invoke-FinderLocalGit -C $tree "--git-dir=$gitDir" "--work-tree=$tree" add -- @paths
        $staged = @(Invoke-FinderLocalGit -c core.quotePath=false diff --cached --name-only)
        if (!$staged.Count) { throw '변경이 없습니다.' }
        foreach ($file in $staged) {
            if ($file -notin $paths -and $file -notmatch '^(src/[\w./-]+\.(rs|cpp)|tools/[\w-]+\.(py|cmd|cpp|ps1)|evidence/[\w./-]+\.(txt|png|md))$') {
                throw "예상 밖의 파일을 확인하세요. $file"
            }
        }
        Invoke-FinderLocalGit commit -m $s.title
    }
    Invoke-FinderLocalGit log -8 --format='%h %an %s'
    Invoke-FinderLocalGit status --short
}
