. ./prep.sh
$D setup | tail -1
sudo apt-get install -qy p7zip-full >/dev/null 2>&1; mkdir x; (cd x; 7z x -y ../NextStudio_0.06_win64.exe >/dev/null); E=$(find x -iname 'NextStudio.exe' | head -1); ls -lR x | head -40
objdump -p "$E" 2>/dev/null | grep 'DLL Name'; python3 -c "
import re;d=open('$E','rb').read();print([m for m in re.findall(rb'[A-Za-z0-9_]+\.(?:dll|DLL)',d)][:60])"
go trace '{"env":{"WINEDEBUG":"fixme+all,+loaddll,+seh,+timestamp"}}' 12000 x
L=$F/logs/last-run.log; grep loaddll $L | grep -oE 'Loaded L.* at [0-9A-F]+: [a-z]+' ; echo ---; grep -nE 'c0000005|fault' $L | head; n=$(grep -nE 'code=c0000005' $L | tail -1 | cut -d: -f1); sed -n "$((n-60)),$((n+40))p" $L | cut -c1-230
go stable '{"cpu":"stable"}'
go nodxgi '{"dll_overrides":{"d2d1":"disabled"}}'
go nodynarec '{"env":{"BOX64_DYNAREC":"0"}}' 60000
