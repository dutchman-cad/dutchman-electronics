Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Board 1 with tracks of several widths, an arc track, two vias of two styles, tracks on both layers.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

File b5.dipxml: DipTrace 5.3.5.1, Units=mm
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
Via style 0 Small: size=0.8 hole=0.4
Via style 1 Big: size=1.4 hole=0.7
Net class 0 Default: width=0.3 clearance=0.2
Components (angle stored in radians):
  Id=0 J1 TWO_THT at 35 20 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1.27 0 angle=0.00 deg; on board 33.7300 20.0000; net 2; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
    pad 2 (2) in pattern at 1.27 0 angle=0.00 deg; on board 36.2700 20.0000; net -1; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
  Id=1 R1 TWO_SMD at 15 10 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1 0 angle=0.00 deg; on board 14.0000 10.0000; net -1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pad 2 (2) in pattern at 1 0 angle=0.00 deg; on board 16.0000 10.0000; net 2; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pattern Line on Top Silk width=0.15: -2,1.2; 2,1.2
    pattern Line on Top Silk width=0.15: -2,-1.2; -2,0.5
Nets:
  0 ARC class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=6 Y=22 Lay=0 Width=0.3
      X=10 Y=22 Lay=0 Width=0.3
      X=14 Y=26 Lay=0 Width=0.3 Arc=Y
      X=18 Y=22 Lay=0 Width=0.3
      X=22 Y=22 Lay=0 Width=0.3
  1 BOT class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=36 Y=6 Lay=1 Width=0.8
      X=46 Y=6 Lay=1 Width=0.8
      X=46 Y=12 Lay=1 Width=0.2
  2 NET1 class=0 pads(comp.pad)=1.2,0.1
    trace 0 from Pad 1.2 to Pad 0.1
      X=16 Y=10 Lay=0 Width=0.5
      X=20 Y=10 Lay=0 Width=0.25
      X=24 Y=10 Lay=0 Width=0.5 ViaStyle=0
      X=28 Y=14 Lay=1 Width=1
      X=28 Y=18 Lay=1 Width=1 ViaStyle=1
      X=33.73 Y=20 Lay=0 Width=0.5
