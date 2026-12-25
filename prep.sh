curl -sS https://api.github.com/repos/BaraMGB/NextStudio/releases/tags/v0.06-alpha | python3 -c "
import json,sys
for a in json.load(sys.stdin)['assets']: print(a['name'],a['size'],a['browser_download_url'])" | tee assets.txt
curl -sSfL -o NextStudio_0.06_win64.exe "$(grep -iE 'win.*\.exe' assets.txt | awk '{print $NF}' | head -1)"; ls -l *.exe; sha256sum NextStudio_0.06_win64.exe
pip install -q pillow --break-system-packages
