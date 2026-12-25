Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Board 1 plus part U1 with one pad of each kind (round, oval, rectangle, rounded rectangle, polygon, D-shape, rectangle rotated 30 degrees, offset hole, slot, slot rotated 30 degrees), an unplated hole inside U1 and a free mounting hole H1.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

File b3.dipxml: DipTrace 5.3.5.1, Units=mm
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
  Id=0 H1 MOUNT at 45 5 angle=0.0000 deg side=(none written) flip=N type=MtHole
    unplated hole in pattern at 0 0 (on board 45.0000 5.0000): keepout=6 drill=3.2
  Id=1 J1 TWO_THT at 35 20 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1.27 0 angle=0.00 deg; on board 33.7300 20.0000; net 0; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
    pad 2 (2) in pattern at 1.27 0 angle=0.00 deg; on board 36.2700 20.0000; net -1; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
  Id=2 R1 TWO_SMD at 15 10 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1 0 angle=0.00 deg; on board 14.0000 10.0000; net -1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pad 2 (2) in pattern at 1 0 angle=0.00 deg; on board 16.0000 10.0000; net 0; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pattern Line on Top Silk width=0.15: -2,1.2; 2,1.2
    pattern Line on Top Silk width=0.15: -2,-1.2; -2,0.5
  Id=3 U1 PAD_ZOO at 14 24 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -10 2 angle=0.00 deg; on board 4.0000 26.0000; net -1; Surface Shape=Ellipse Width=1.5 Height=1.5
    pad 2 (2) in pattern at -6 2 angle=0.00 deg; on board 8.0000 26.0000; net -1; Surface Shape=Obround Width=2 Height=1
    pad 3 (3) in pattern at -2 2 angle=0.00 deg; on board 12.0000 26.0000; net -1; Surface Shape=Rectangle Width=2 Height=1 Corner=0
    pad 4 (4) in pattern at 2 2 angle=0.00 deg; on board 16.0000 26.0000; net -1; Surface Shape=Rectangle Width=2 Height=1.2 Corner=0.3
    pad 5 (5) in pattern at 6 2 angle=0.00 deg; on board 20.0000 26.0000; net -1; Surface Shape=Polygon Width=2 Height=2 points=-1,-1;1,-1;1,0;0,1;-1,1
    pad 6 (6) in pattern at 10 2 angle=0.00 deg; on board 24.0000 26.0000; net -1; Surface Shape=D-shape Width=2 Height=1.2
    pad 7 (7) in pattern at -10 -2 angle=30.00 deg; on board 4.0000 22.0000; net -1; Surface Shape=Rectangle Width=2 Height=1 Corner=0
    pad 8 (8) in pattern at -5 -2 angle=0.00 deg; on board 9.0000 22.0000; net -1; Through Shape=Obround Width=3 Height=1.8 XOff=0.6 YOff=0.2 holetype=Round hole=1
    pad 9 (9) in pattern at 0 -2 angle=0.00 deg; on board 14.0000 22.0000; net -1; Through Shape=Obround Width=3 Height=1.8 XOff=0 YOff=0 holetype=Obround hole=2 holeh=0.8
    pad 10 (10) in pattern at 5 -2 angle=30.00 deg; on board 19.0000 22.0000; net -1; Through Shape=Obround Width=3 Height=1.8 XOff=0 YOff=0 holetype=Obround hole=2 holeh=0.8
    unplated hole in pattern at 10 -2 (on board 24.0000 22.0000): keepout=3 drill=2.2
    pattern Line on Top Silk width=0.15: -12,-4; 12,-4
    pattern Line on Top Silk width=0.15: 12,-4; 12,4
    pattern Line on Top Silk width=0.15: 12,4; -12,4
    pattern Line on Top Silk width=0.15: -12,4; -12,-4
Nets:
  0 NET1 class=0 pads(comp.pad)=2.2,1.1
    trace 0 from Pad 2.2 to Pad 1.1
      X=16 Y=10 Lay=0 Width=0.5
      X=24 Y=10 Lay=0 Width=0.5
      X=33.73 Y=20 Lay=0 Width=0.5
