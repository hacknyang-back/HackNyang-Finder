"""저장소 문서의 상대 링크가 실제 파일을 가리키는지 본다."""
import re, subprocess, sys
from pathlib import Path
bad = []
names = subprocess.check_output(['git', 'ls-files', '-co', '--exclude-standard', '*.md'], encoding='utf8').splitlines()
for name in names:
    file = Path(name)
    if not file.is_file():
        continue
    text = re.sub(r'~~~.*?~~~|```.*?```', '', file.read_text(encoding='utf8'), flags=re.S)
    for link in re.findall(r'\]\(([^)\s]+)\)|src="([^"]+)"', text):
        link = (link[0] or link[1]).split('#')[0]
        if link and not re.match(r'[a-z]+:', link) and not (file.parent / link).exists():
            bad.append(f'{name}: {link}')
print('\n'.join(bad) or f'문서 {len(names)}개의 링크 확인')
sys.exit(bool(bad))
