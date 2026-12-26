Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Board 1 plus nets that each test one kind of via mark (ViaStyle on a trace point), two static vias (one blind, Top to Plane1) and a Plane layer between Top and Bottom.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

Which positions the exported drill files hold (X Y in mm):
DRILLED, Through.drl
  30 26   net NB: layer changes Top->Bottom inside one trace, ViaStyle set
  42 4    net NG: layer changes Top->Bottom inside one trace, no ViaStyle in our input; DipTrace wrote ViaStyle="0" itself
  42 14   static via V1 (Type="Via", through style)
  33.73 20 and 36.27 20  J1 pads
DRILLED, "1-2 (Top-Plane1).drl"
  46 14   static via V2 (blind style, Lay1=0 Lay2=1)
NOT DRILLED (although a point there carries ViaStyle="0")
  12 26   net NA: middle point of a trace that stays on Top
  12 4    net NC: a Top trace and a separate Bottom trace end at the same point, ViaStyle on both, both ends Free
  30 4    net ND: last point of a free-ending trace
Layout Information: Vias 4 (NB, NG, V1, V2), Holes 6, Through 5, Blind/Buried 1.

Holes in the drill files of b10 (X Y diameter, mm):
  1-2 (Top-Plane1).drl: 46.00 14.00 0.4
  Through.drl: 42.00 14.00 0.5
  Through.drl: 42.00 4.00 0.5
  Through.drl: 30.00 26.00 0.5
  Through.drl: 33.73 20.00 1.0
  Through.drl: 36.27 20.00 1.0
Via marks in the file that are NOT drilled: 
  net NA trace 0 point at 12 26, Lay=0
  net NC trace 0 point at 12 4, Lay=0
  net NC trace 1 point at 12 4, Lay=2
  net ND trace 0 point at 30 4, Lay=0

File b10.dipxml: DipTrace 5.3.5.1, Units=mm
Outline points (X Y; Arc=Y marks the middle point of a three-point arc):
  0 0 Arc=N
  50 0 Arc=N
  50 30 Arc=N
  0 30 Arc=N
Copper layers: 0=Top (Signal), 1=Plane1 (Plane), 2=Bottom (Signal)
Stack 4 Layers Default Stackup:
  lay=-1 Dielectric Solder Resist thickness=0.01 constant=3.5
  lay=0 Conductor Copper 1 Oz thickness=0.0348 constant=0
  lay=-1 Dielectric Prepreg 2113 thickness=0.102 constant=4.6
  lay=-1 Dielectric Prepreg 2113 thickness=0.102 constant=4.6
  lay=1 Plane Copper 1 Oz thickness=0.0348 constant=0
  lay=-1 Dielectric FR-4 thickness=1 constant=4.6
  lay=2 Conductor Copper 1 Oz thickness=0.0348 constant=0
  lay=-1 Dielectric Solder Resist thickness=0.01 constant=3.5
Via style 0 Default: size=1 hole=0.5
Via style 1 Blind: size=0.8 hole=0.4 Lay1=0 Lay2=1
Plane layer 1 is on net 7
Net class 0 Default: width=0.3 clearance=0.2
Components (angle stored in radians):
  Id=0 J1 TWO_THT at 35 20 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1.27 0 angle=0.00 deg; on board 33.7300 20.0000; net 5; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
    pad 2 (2) in pattern at 1.27 0 angle=0.00 deg; on board 36.2700 20.0000; net -1; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
  Id=1 R1 TWO_SMD at 15 10 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1 0 angle=0.00 deg; on board 14.0000 10.0000; net -1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pad 2 (2) in pattern at 1 0 angle=0.00 deg; on board 16.0000 10.0000; net 5; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pattern Line on Top Silk width=0.15: -2,1.2; 2,1.2
    pattern Line on Top Silk width=0.15: -2,-1.2; -2,0.5
  Id=2 V1 VIA at 42 14 angle=0.0000 deg side=(none written) flip=N type=Via
    static via: ViaStyle=0 net=4
  Id=3 V2 VIA at 46 14 angle=0.0000 deg side=(none written) flip=N type=Via
    static via: ViaStyle=1 net=7
Nets:
  0 NA class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=6 Y=26 Lay=0 Width=0.3
      X=12 Y=26 Lay=0 Width=0.3 ViaStyle=0
      X=18 Y=26 Lay=0 Width=0.3
  1 NB class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=24 Y=26 Lay=0 Width=0.3
      X=30 Y=26 Lay=0 Width=0.3 ViaStyle=0
      X=36 Y=26 Lay=2 Width=0.3
  2 NC class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=6 Y=4 Lay=0 Width=0.3
      X=12 Y=4 Lay=0 Width=0.3 ViaStyle=0
    trace 1 from Free -1.-1 to Free -1.-1
      X=18 Y=4 Lay=2 Width=0.3
      X=12 Y=4 Lay=2 Width=0.3 ViaStyle=0
  3 ND class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=24 Y=4 Lay=0 Width=0.3
      X=30 Y=4 Lay=0 Width=0.3 ViaStyle=0
  4 NE class=0 pads(comp.pad)=
  5 NET1 class=0 pads(comp.pad)=1.2,0.1
    trace 0 from Pad 1.2 to Pad 0.1
      X=16 Y=10 Lay=0 Width=0.5
      X=24 Y=10 Lay=0 Width=0.5
      X=33.73 Y=20 Lay=0 Width=0.5
  6 NG class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=38 Y=4 Lay=0 Width=0.3
      X=42 Y=4 Lay=0 Width=0.3 ViaStyle=0
      X=46 Y=4 Lay=2 Width=0.3
  7 PLN class=0 pads(comp.pad)=
