Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Board 1 with a second net class and net, renamed copper layers, a non-signal layer, a changed stack-up (0.8 core) and a generated (Outline) 3D body on R1.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

File b8.dipxml: DipTrace 5.3.5.1, Units=mm
Outline points (X Y; Arc=Y marks the middle point of a three-point arc):
  0 0 Arc=N
  50 0 Arc=N
  50 30 Arc=N
  0 30 Arc=N
Copper layers: 0=Front (Signal), 1=Back (Signal)
Non-signal layer 0: Notes, side Top
Stack Test Stack:
  lay=-1 Dielectric Solder Resist thickness=0.02 constant=3.3
  lay=0 Conductor Copper 2 Oz thickness=0.07 constant=0
  lay=-1 Dielectric Core thickness=0.8 constant=4.2
  lay=1 Conductor Copper 1 Oz thickness=0.035 constant=0
  lay=-1 Dielectric Solder Resist thickness=0.02 constant=3.3
Via style 0 Default: size=1 hole=0.5
Net class 0 Default: width=0.25 clearance=0.2
Net class 1 Power: width=1 clearance=0.4
Components (angle stored in radians):
  Id=0 J1 TWO_THT at 35 20 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1.27 0 angle=0.00 deg; on board 33.7300 20.0000; net 0; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
    pad 2 (2) in pattern at 1.27 0 angle=0.00 deg; on board 36.2700 20.0000; net 1; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
  Id=1 R1 TWO_SMD at 15 10 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1 0 angle=0.00 deg; on board 14.0000 10.0000; net 1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pad 2 (2) in pattern at 1 0 angle=0.00 deg; on board 16.0000 10.0000; net 0; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pattern Line on Top Silk width=0.15: -2,1.2; 2,1.2
    pattern Line on Top Silk width=0.15: -2,-1.2; -2,0.5
    3D model: Mirror=N NoSearch=N Units=mm IPC_XOff=0 IPC_YOff=0 AutoHeight=2.5 AutoColor=255 Type=Outline KeepPins=N
Nets:
  0 NET1 class=0 pads(comp.pad)=1.2,0.1
    trace 0 from Pad 1.2 to Pad 0.1
      X=16 Y=10 Lay=0 Width=0.5
      X=24 Y=10 Lay=0 Width=0.5
      X=33.73 Y=20 Lay=0 Width=0.5
  1 PWR class=1 pads(comp.pad)=1.1,0.2
    trace 0 from Pad 1.1 to Pad 0.2
      X=14 Y=10 Lay=0 Width=1
      X=14 Y=25 Lay=0 Width=1 ViaStyle=0
      X=36.27 Y=20 Lay=1 Width=1
Shape 0 Line: AllLayers=N Layer=Non-Signal LayId=0 LineWidth=0.3; points 5,5; 20,5
