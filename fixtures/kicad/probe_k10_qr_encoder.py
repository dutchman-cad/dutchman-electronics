"""Original CC0 encoder probes. Observe KiCad only as a program."""
import pcbnew as p
import json, sys
from pathlib import Path
out=Path(sys.argv[1]);out.mkdir(exist_ok=True)
# Published QR character capacities, versions 1..6, ordered L/M/Q/H.
caps={
'numeric':[[41,77,127,187,255,322],[34,63,101,149,202,255],[27,48,77,111,144,178],[17,34,58,82,106,139]],
'alphanumeric':[[25,47,77,114,154,195],[20,38,61,90,122,154],[16,29,47,67,87,108],[10,20,35,50,64,84]],
'byte':[[17,32,53,78,106,134],[14,26,42,62,84,106],[11,20,32,46,60,74],[7,14,24,34,44,58]]}
cases=[]
for mode,levels in caps.items():
 for e,counts in zip('LMQH',levels):
  for v in range(1,7):
   length=1 if v==1 else counts[v-2]+1
   seed={'numeric':'0123456789','alphanumeric':'ABCD 0123$%*+-./:','byte':'abcdefghij'}[mode]
   cases.append(dict(name=f'{mode}-{e}-v{v}',text=(seed*((length+len(seed)-1)//len(seed)))[:length],ecc=e))
for e in 'LMQH':
 for text in ['Original CC0 QR mask probe 0123456789','a'+'0123456789'*8,'0123456789'*8+'a','ABCD'*15+'a'+'1234567890'*5,'hello','CC0','A','12345678901234567890a12345678901234567890','a123A']:
  cases.append(dict(name=f'mixed-{e}-{len(cases)}',text=text,ecc=e))
for kind, seed in [('digits','1234567890'),('alpha','ABCDEFGHIJ')]:
 for length in [2,3,4,5,6,7,8,12,13,14]:
  run=(seed*2)[:length]
  for text in [run+'a', 'a'+run, 'a'+run+'b']:
   cases.append(dict(name=f'boundary-{kind}-{len(cases)}',text=text,ecc='L'))
# Save file text with explicit ECC rather than depending on scripting enum names.
head='(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (25 "Edge.Cuts" user))\n'
src=head+''.join(f'(barcode (type qr) (at {10+(i%12)*12} {10+(i//12)*12} 0) (size 8 8) (text {json.dumps(c["text"])}) (layer "F.Mask") (ecc_level {c["ecc"]}) (text_height 1.27) (hide yes) (knockout no))\n' for i,c in enumerate(cases))+'(gr_rect (start 0 0) (end 156 180) (stroke (width 0.05) (type solid)) (fill none) (layer "Edge.Cuts")))'
board=out/'encoder.kicad_pcb';board.write_text(src)
b=p.LoadBoard(str(board));drawings=sorted((q for q in b.GetDrawings() if isinstance(q,p.PCB_BARCODE)),key=lambda q:(q.GetPosition().y,q.GetPosition().x))
assert len(drawings)==len(cases)
def fmt(rows,second=False):
 n=len(rows)
 coords=([(8,i) for i in range(6)]+[(8,7),(8,8),(7,8)]+[(14-i,8) for i in range(9,15)]) if not second else ([(n-1-i,8) for i in range(8)]+[(8,n-15+i) for i in range(8,15)])
 return sum(int(rows[y][x])<<i for i,(x,y) in enumerate(coords))
def code(e,m):
 d=({'L':1,'M':0,'Q':3,'H':2}[e]<<3)|m
 r=d
 for _ in range(10):r=(r<<1)^((r>>9)*0x537)
 return ((d<<10)|r)^0x5412
for c,q in zip(cases,drawings):
 poly=p.SHAPE_POLY_SET();q.TransformShapeToPolygon(poly,q.GetLayer(),0,p.FromMM(.001))
 xs=sorted({poly.CVertex(i).x for i in range(poly.TotalVertices())})
 pitch=min(b-a for a,b in zip(xs,xs[1:]) if b-a>10)
 n=round(q.GetWidth()/pitch)
 assert n in range(21,178,4),(c,n,pitch)
 at=q.GetPosition();ax,ay=at.x,at.y;size=q.GetWidth()
 rows=[''.join('1' if poly.Contains(p.VECTOR2I(round(ax-size/2+(x+.5)*size/n),round(ay-size/2+(y+.5)*size/n))) else '0' for x in range(n)) for y in range(n)]
 f=fmt(rows);assert f==fmt(rows,True)
 matches=[(e,m) for e in 'LMQH' for m in range(8) if code(e,m)==f];assert len(matches)==1
 c.update(rows=rows,version=(n-17)//4,decoded_ecc=matches[0][0],mask=matches[0][1],format_bits=f)
(out/'matrices.json').write_text(json.dumps(cases,indent=2)+'\n')
print(len(cases),'matrices sampled')
