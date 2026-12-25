Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
A second trace that ends on the middle point of a first trace (Connected2="Trace" Object2=0 Point2=1), in five combinations of layer and ViaStyle.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

Nets (join point): JA 9 24 branch Bottom, ViaStyle on branch end; JB 25 24 branch Bottom, ViaStyle on host point;
JC 41 24 branch Bottom, no ViaStyle; JD 9 10 branch Top, ViaStyle on branch end; JE 25 10 branch Bottom, ViaStyle on both.
Our input wrote each branch with Connected2="Trace" Object2=0 SubObject2=-1 Point2=1. DipTrace did NOT keep the join:
it saved Connected2="Free" (leaving Object2="0" Point2="1" behind). So these are unconnected traces that only touch,
and none is drilled (Layout Information: Vias 0). See 14-via-joined for a real join.

Holes in the drill files of b13 (X Y diameter, mm):
  Through.drl: 33.73 20.00 1.0
  Through.drl: 36.27 20.00 1.0
Via marks in the file that are NOT drilled: 
  net JA trace 1 point at 9 24, Lay=1
  net JB trace 0 point at 25 24, Lay=0
  net JD trace 1 point at 9 10, Lay=0
  net JE trace 0 point at 25 10, Lay=0
  net JE trace 1 point at 25 10, Lay=1

File b13.dipxml: DipTrace 5.3.5.1, Units=mm
Outline points (X Y; Arc=Y marks the middle point of a three-point arc):
  0 0 Arc=N
  50 0 Arc=N
  50 30 Arc=N
  0 30 Arc=N
Copper layers: 0=Top (Signal), 1=Bottom (Signal)
Stack 2 Layers Default Stackup:
  lay=-1 Dielectric Solder Resist thickness=0.01 constant=3.5
  lay=0 Conductor Copper 1 Oz thickness=0.0348 constant=0
  lay=-1 Dielectric FR-4 thickness=1.5 constant=4.6
  lay=1 Conductor Copper 1 Oz thickness=0.0348 constant=0
  lay=-1 Dielectric Solder Resist thickness=0.01 constant=3.5
Via style 0 Default: size=1 hole=0.5
Net class 0 Default: width=0.3 clearance=0.2
Components (angle stored in radians):
  Id=0 J1 TWO_THT at 35 20 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1.27 0 angle=0.00 deg; on board 33.7300 20.0000; net 0; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
    pad 2 (2) in pattern at 1.27 0 angle=0.00 deg; on board 36.2700 20.0000; net -1; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
  Id=1 R1 TWO_SMD at 15 10 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1 0 angle=0.00 deg; on board 14.0000 10.0000; net -1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pad 2 (2) in pattern at 1 0 angle=0.00 deg; on board 16.0000 10.0000; net 0; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pattern Line on Top Silk width=0.15: -2,1.2; 2,1.2
    pattern Line on Top Silk width=0.15: -2,-1.2; -2,0.5
Nets:
  0 JA class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=4 Y=24 Lay=0 Width=0.3
      X=9 Y=24 Lay=0 Width=0.3
      X=14 Y=24 Lay=0 Width=0.3
    trace 1 from Free -1.-1 to Free 0.-1
      X=9 Y=18 Lay=1 Width=0.3
      X=9 Y=24 Lay=1 Width=0.3 ViaStyle=0
  1 JB class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=20 Y=24 Lay=0 Width=0.3
      X=25 Y=24 Lay=0 Width=0.3 ViaStyle=0
      X=30 Y=24 Lay=0 Width=0.3
    trace 1 from Free -1.-1 to Free 0.-1
      X=25 Y=18 Lay=1 Width=0.3
      X=25 Y=24 Lay=1 Width=0.3
  2 JC class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=36 Y=24 Lay=0 Width=0.3
      X=41 Y=24 Lay=0 Width=0.3
      X=46 Y=24 Lay=0 Width=0.3
    trace 1 from Free -1.-1 to Free 0.-1
      X=41 Y=18 Lay=1 Width=0.3
      X=41 Y=24 Lay=1 Width=0.3
  3 JD class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=4 Y=10 Lay=0 Width=0.3
      X=9 Y=10 Lay=0 Width=0.3
      X=14 Y=10 Lay=0 Width=0.3
    trace 1 from Free -1.-1 to Free 0.-1
      X=9 Y=4 Lay=0 Width=0.3
      X=9 Y=10 Lay=0 Width=0.3 ViaStyle=0
  4 JE class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=20 Y=10 Lay=0 Width=0.3
      X=25 Y=10 Lay=0 Width=0.3 ViaStyle=0
      X=30 Y=10 Lay=0 Width=0.3
    trace 1 from Free -1.-1 to Free 0.-1
      X=25 Y=4 Lay=1 Width=0.3
      X=25 Y=10 Lay=1 Width=0.3 ViaStyle=0
