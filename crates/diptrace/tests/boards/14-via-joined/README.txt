Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Board 1 plus a Bottom trace routed by hand in the program from the middle of the Top trace.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

Made in the program, not by XML: opened 01-base, Route > Manual Routing > Add Trace, clicked the middle of the Top
trace of NET1 with the segment layer Top, switched to Bottom, clicked below, Enter. DipTrace then:
  - added a point at 20.08333 10 to the host trace (Lay 0 on both sides of it) with ViaStyle="0",
  - wrote the branch as Trace 1 with Connected1="Trace" Object1="0" SubObject1="0" Point1="1", its first point Lay="1"
    with ViaStyle="0",
  - drilled a via there (Through.drl, 0.5).
So the via is real although neither trace changes layer by itself.

Holes in the drill files of b14 (X Y diameter, mm):
  Through.drl: 20.08 10.00 0.5
  Through.drl: 33.73 20.00 1.0
  Through.drl: 36.27 20.00 1.0
Via marks in the file that are NOT drilled: none (the file has 2 via marks)

File b14.dipxml: DipTrace 5.3.5.1, Units=mm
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
  0 NET1 class=0 pads(comp.pad)=1.2,0.1
    trace 0 from Pad 1.2 to Pad 0.1
      X=16 Y=10 Lay=0 Width=0.5
      X=20.08333 Y=10 Lay=0 Width=0.5 ViaStyle=0
      X=24 Y=10 Lay=0 Width=0.5
      X=33.73 Y=20 Lay=0 Width=0.5
    trace 1 from Trace 0.0 to Free -1.-1
      X=20.08333 Y=10 Lay=1 Width=0.5 ViaStyle=0
      X=20.08333 Y=2.66667 Lay=1 Width=0.3
