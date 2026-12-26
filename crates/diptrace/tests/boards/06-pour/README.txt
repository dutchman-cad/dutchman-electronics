Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Copper pour on GND (4 spoke thermals, 0.4 wide, clearance 0.3) with a foreign track through it. b6 is poured; b6u is the same board with the pour not poured.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

File b6.dipxml: DipTrace 5.3.5.1, Units=mm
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
  0 GND class=0 pads(comp.pad)=
  1 SIG class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=26 Y=3 Lay=0 Width=0.5
      X=26 Y=27 Lay=0 Width=0.5
Copper pour: Id=0 NetId=0 Lay=0 Priority=0 Poured=Y Type=Solid Clearance=0.3 UseNetClearance=N BoardClearance=0.5 LineWidth=0.25 LineSpacing=0.25 MinimumArea=0 Spoke=4 spoke SpokeWidth=0.4 ViaDirect=Y SMD_Separate=N SMD_Spoke=4 spoke SMD_SpokeWidth=0.4 RatlineMode=Automaticaly SnapToBoard=N IslandRegion=N IslandInternal=N IslandConnection=N RegionsDone=Y
  outline: 5,3; 45,3; 45,27; 5,27

File b6u.dipxml: DipTrace 5.3.5.1, Units=mm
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
  0 GND class=0 pads(comp.pad)=
  1 SIG class=0 pads(comp.pad)=
    trace 0 from Free -1.-1 to Free -1.-1
      X=26 Y=3 Lay=0 Width=0.5
      X=26 Y=27 Lay=0 Width=0.5
Copper pour: Id=0 NetId=0 Lay=0 Priority=0 Type=Solid Clearance=0.3 UseNetClearance=N BoardClearance=0.5 LineWidth=0.25 LineSpacing=0.25 MinimumArea=0 Spoke=4 spoke SpokeWidth=0.4 ViaDirect=Y SMD_Separate=N SMD_Spoke=4 spoke SMD_SpokeWidth=0.4 RatlineMode=Automaticaly SnapToBoard=N IslandRegion=N IslandInternal=N IslandConnection=N RegionsDone=N
  outline: 5,3; 45,3; 45,27; 5,27
