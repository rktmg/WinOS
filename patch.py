import struct,sys
p=sys.argv[1]; b=bytearray(open(p,'rb').read())
A,B,S,R,T=0x75b4,0x7566,0x75d0,0x75d4,0x77d0
short=lambda at,to:bytes([0xeb,(to-at-2)&255])
def put(at,new,old):
    assert bytes(b[at:at+len(old)])==old,(hex(at),b[at:at+len(old)].hex()); b[at:at+len(new)]=new; print(hex(at),old.hex(),new.ljust(len(old),b'\x90').hex()); b[at+len(new):at+len(old)]=b'\x90'*(len(old)-len(new))
oa=bytes(b[A:A+12]); ob=bytes(b[B:B+10])
put(S,short(S,A),bytes.fromhex('4883ec28'))
put(A,bytes.fromhex('4883ec28')+bytes.fromhex('66837e0220')+short(A+9,B),oa)
put(B,b'\x0f\x87'+struct.pack('<i',T-B-6)+short(B+6,R),ob)
open(p,'wb').write(b)
