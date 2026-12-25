. ./prep.sh
$D setup | tail -1
sudo apt-get install -qy p7zip-full >/dev/null 2>&1; mkdir x; (cd x; 7z x -y ../NextStudio_0.06_win64.exe >/dev/null); E=$(find x -iname 'NextStudio.exe' | head -1)
go before '{}' 
python3 patch.py $R/opt/wine/lib/wine/x86_64-unix/winealsa.so
go after '{}' 20000
cat $F/logs/last-run.log | tail -30
conf '{}'; timeout 200 $D run "$E" wait:25000 windows audio procs shot:/tmp/r.png click:640,360 wait:3000 shot:/tmp/s.png 2>&1 | tail; shot late /tmp/s.png
$D run test64.exe wait:2000 windows audio click:140,180 wait:2000 audio | tail -5
