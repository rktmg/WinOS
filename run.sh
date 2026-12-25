. ./prep.sh
$D setup | tail -2
sudo apt-get install -qy p7zip-full >/dev/null 2>&1; mkdir x; (cd x; 7z x -y ../NextStudio_0.06_win64.exe >/dev/null; find . -type f | head -40)
echo "### INSTALL"; $D run NextStudio_0.06_win64.exe wait:4000 windows shot:/tmp/a.png key:36 wait:2000 shot:/tmp/b.png key:36 wait:2000 key:36 wait:2000 key:36 wait:6000 shot:/tmp/c.png key:36 wait:2000 key:36 wait:2000 windows 2>&1 | tail -30
for i in a b c; do shot inst$i /tmp/$i.png; done
E=$(find x -iname 'NextStudio.exe' | head -1); python3 - "$E" <<'P'
import sys,subprocess
print(subprocess.run("objdump -p '%s' | grep 'DLL Name'"%sys.argv[1],shell=True,capture_output=True,text=True).stdout)
P
echo "### RUN"; $D run "$E" wait:15000 windows shot:/tmp/r.png 2>&1 | tail -60; shot run /tmp/r.png; cat $F/logs/last-run.log | tail -60
find $P/drive_c -newer x -iname '*nextstudio*' | head; find $P/drive_c/users -iname '*.log' | head
