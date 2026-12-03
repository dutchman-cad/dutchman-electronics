"""Original CC0 QR decoding measurements; no KiCad source is used."""
import sys, json
from pathlib import Path
root=Path(sys.argv[1])
a=json.loads((root/'matrices.json').read_text())
blocks={'L':[1,1,1,1,1,2,2,2],'M':[1,1,1,2,2,4,4,4],'Q':[1,1,2,2,4,4,6,6],'H':[1,1,2,4,4,4,5,6]}
ecs={'L':[7,10,15,20,26,18,20,24],'M':[10,16,26,18,24,16,18,22],'Q':[13,22,18,26,18,24,18,22],'H':[17,28,22,16,22,28,26,26]}
def decode(s):
 rows=s['rows'];n=len(rows);v=s['version'];m=s['mask'];f=set()
 def rect(x,y,w,h):
  f.update((c,r) for r in range(y,y+h) for c in range(x,x+w))
 rect(0,0,9,9);rect(n-8,0,8,9);rect(0,n-8,9,8)
 rect(6,0,1,n);rect(0,6,n,1)
 centers={1:[],2:[6,18],3:[6,22],4:[6,26],5:[6,30],6:[6,34],7:[6,22,38],8:[6,24,42]}[v]
 for y in centers:
  for x in centers:
   if (x==6 and y in [6,n-7]) or (y==6 and x==n-7):continue
   rect(x-2,y-2,5,5)
 if v>=7:rect(n-11,0,3,6);rect(0,n-11,6,3)
 bits=[];right=n-1;up=True
 while right>=1:
  if right==6:right=5
  for y in (range(n-1,-1,-1) if up else range(n)):
   for x in [right,right-1]:
    if (x,y) in f:continue
    mask=[(x+y)%2==0,y%2==0,x%3==0,(x+y)%3==0,(x//3+y//2)%2==0,x*y%2+x*y%3==0,(x*y%2+x*y%3)%2==0,((x+y)%2+x*y%3)%2==0][m]
    bits.append((rows[y][x]=='1')^mask)
  right-=2;up=not up
 raw=[sum(int(b)<< (7-i) for i,b in enumerate(bits[j:j+8])) for j in range(0,len(bits)-7,8)]
 nb=blocks[s['ecc']][v-1];ec=ecs[s['ecc']][v-1];short=len(raw)//nb-ec;ns=nb-len(raw)%nb
 data=[[] for _ in range(nb)];pos=0
 for j in range(short+1):
  for k in range(nb):
   if j<short or k>=ns:data[k].append(raw[pos]);pos+=1
 bits=''.join(f'{b:08b}' for block in data for b in block);pos=0;segs=[]
 def take(n):
  nonlocal pos
  z=int(bits[pos:pos+n],2);pos+=n;return z
 while pos+4<=len(bits):
  mode=take(4)
  if mode==0:break
  assert mode in [1,2,4],(s['name'],mode,pos)
  count=take({1:10,2:9,4:8}[mode]);txt=''
  if mode==4:txt=bytes(take(8) for _ in range(count)).decode()
  if mode==1:
   for j in range(0,count,3):
    size=min(3,count-j);txt+=str(take({1:4,2:7,3:10}[size])).zfill(size)
  if mode==2:
   chars='0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:'
   for j in range(0,count,2):
    if j+1<count:z=take(11);txt+=chars[z//45]+chars[z%45]
    else:txt+=chars[take(6)]
  segs.append([mode,txt])
 assert ''.join(t for _,t in segs)==s['text'],s['name']
 return segs
for s in a:
 s['segments']=decode(s)
 print(s['name'],[(m,len(t)) for m,t in s['segments']])
(root/'decoded.json').write_text(json.dumps(a,indent=2)+'\n')
