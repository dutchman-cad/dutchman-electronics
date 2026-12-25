Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Board 1 saved with the display units set to inch (b9-inch) and to mil (b9-mil).

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

File b9-inch.dipxml: DipTrace 5.3.5.1, Units=inch
Outline points (X Y; Arc=Y marks the middle point of a three-point arc):
  0 0 Arc=N
  1.968504 0 Arc=N
  1.968504 1.181102 Arc=N
  0 1.181102 Arc=N
Copper layers: 0=Top (Signal), 1=Bottom (Signal)
Stack 2 Layers Default Stackup:
  lay=-1 Dielectric Solder Resist thickness=0.000394 constant=3.5
  lay=0 Conductor Copper 1 Oz thickness=0.00137 constant=0
  lay=-1 Dielectric FR-4 thickness=0.059055 constant=4.6
  lay=1 Conductor Copper 1 Oz thickness=0.00137 constant=0
  lay=-1 Dielectric Solder Resist thickness=0.000394 constant=3.5
Via style 0 Default: size=0.03937 hole=0.019685
Net class 0 Default: width=0.011811 clearance=0.007874
Components (angle stored in radians):
  Id=0 J1 TWO_THT at 1.377953 0.787402 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -0.05 0 angle=0.00 deg; on board 1.3280 0.7874; net 0; Through Shape=Ellipse Width=0.070866 Height=0.070866 XOff=0 YOff=0 holetype=Round hole=0.03937
    pad 2 (2) in pattern at 0.05 0 angle=0.00 deg; on board 1.4280 0.7874; net -1; Through Shape=Ellipse Width=0.070866 Height=0.070866 XOff=0 YOff=0 holetype=Round hole=0.03937
  Id=1 R1 TWO_SMD at 0.590551 0.393701 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -0.03937 0 angle=0.00 deg; on board 0.5512 0.3937; net -1; Surface Shape=Rectangle Width=0.047244 Height=0.055118 Corner=0
    pad 2 (2) in pattern at 0.03937 0 angle=0.00 deg; on board 0.6299 0.3937; net 0; Surface Shape=Rectangle Width=0.047244 Height=0.055118 Corner=0
    pattern Line on Top Silk width=0.005906: -0.07874,0.047244; 0.07874,0.047244
    pattern Line on Top Silk width=0.005906: -0.07874,-0.047244; -0.07874,0.019685
Nets:
  0 NET1 class=0 pads(comp.pad)=1.2,0.1
    trace 0 from Pad 1.2 to Pad 0.1
      X=0.629921 Y=0.393701 Lay=0 Width=0.019685
      X=0.944882 Y=0.393701 Lay=0 Width=0.019685
      X=1.327953 Y=0.787402 Lay=0 Width=0.019685

File b9-mil.dipxml: DipTrace 5.3.5.1, Units=mil
Outline points (X Y; Arc=Y marks the middle point of a three-point arc):
  0 0 Arc=N
  1968.5039 0 Arc=N
  1968.5039 1181.1024 Arc=N
  0 1181.1024 Arc=N
Copper layers: 0=Top (Signal), 1=Bottom (Signal)
Stack 2 Layers Default Stackup:
  lay=-1 Dielectric Solder Resist thickness=0.3937 constant=3.5
  lay=0 Conductor Copper 1 Oz thickness=1.37 constant=0
  lay=-1 Dielectric FR-4 thickness=59.0551 constant=4.6
  lay=1 Conductor Copper 1 Oz thickness=1.37 constant=0
  lay=-1 Dielectric Solder Resist thickness=0.3937 constant=3.5
Via style 0 Default: size=39.3701 hole=19.685
Net class 0 Default: width=11.811 clearance=7.874
Components (angle stored in radians):
  Id=0 J1 TWO_THT at 1377.9528 787.4016 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -50 0 angle=0.00 deg; on board 1327.9528 787.4016; net 0; Through Shape=Ellipse Width=70.8661 Height=70.8661 XOff=0 YOff=0 holetype=Round hole=39.3701
    pad 2 (2) in pattern at 50 0 angle=0.00 deg; on board 1427.9528 787.4016; net -1; Through Shape=Ellipse Width=70.8661 Height=70.8661 XOff=0 YOff=0 holetype=Round hole=39.3701
  Id=1 R1 TWO_SMD at 590.5512 393.7008 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -39.3701 0 angle=0.00 deg; on board 551.1811 393.7008; net -1; Surface Shape=Rectangle Width=47.2441 Height=55.1181 Corner=0
    pad 2 (2) in pattern at 39.3701 0 angle=0.00 deg; on board 629.9213 393.7008; net 0; Surface Shape=Rectangle Width=47.2441 Height=55.1181 Corner=0
    pattern Line on Top Silk width=5.9055: -78.7402,47.2441; 78.7402,47.2441
    pattern Line on Top Silk width=5.9055: -78.7402,-47.2441; -78.7402,19.685
Nets:
  0 NET1 class=0 pads(comp.pad)=1.2,0.1
    trace 0 from Pad 1.2 to Pad 0.1
      X=629.9213 Y=393.7008 Lay=0 Width=19.685
      X=944.8819 Y=393.7008 Lay=0 Width=19.685
      X=1327.9528 Y=787.4016 Lay=0 Width=19.685
