Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Board 1 with silkscreen lines, arcs, filled shapes and text on both sides (two sizes, rotated, bottom text), and its own mask and paste settings on R1 pad 2.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

File b7.dipxml: DipTrace 5.3.5.1, Units=mm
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
    pad 2 (2) in pattern at 1 0 angle=0.00 deg; on board 16.0000 10.0000; net 0; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0 maskpaste[TopMask=Open TopPaste=No Solder CustomSwell=0.25]
    pattern Line on Top Silk width=0.15: -2,1.2; 2,1.2
    pattern Line on Top Silk width=0.15: -2,-1.2; -2,0.5
Nets:
  0 NET1 class=0 pads(comp.pad)=1.2,0.1
    trace 0 from Pad 1.2 to Pad 0.1
      X=16 Y=10 Lay=0 Width=0.5
      X=24 Y=10 Lay=0 Width=0.5
      X=33.73 Y=20 Lay=0 Width=0.5
Shape 0 Line: AllLayers=N Layer=Top Silk LayId=0 LineWidth=0.2; points 3,3; 13,3
Shape 1 Arc: AllLayers=N Layer=Top Silk LayId=0 LineWidth=0.3; points 16,3; 20,7; 24,3
Shape 2 FillRect: AllLayers=N Layer=Top Silk LayId=0; points 3,17; 9,14
Shape 3 Polygon: AllLayers=N Layer=Top Silk LayId=0; points 12,14; 18,14; 15,18
Shape 4 Text: AllLayers=N Layer=Top Silk LayId=0 Angle=0 HorzAlign=Center VertAlign=Center TextAlign=Left Inverted=N FontVector=Y FontMono=N FontSize=10 FontSizeFloat=10 FontWidth=-2 FontScale=1 LineSpacing=1.2 TextWidth=13.77846 TextHeight=4.935; points 10,26; text ['ABC 10'] font Tahoma
Shape 5 Text: AllLayers=N Layer=Top Silk LayId=0 Angle=0 HorzAlign=Center VertAlign=Center TextAlign=Left Inverted=N FontVector=Y FontMono=N FontSize=20 FontSizeFloat=20 FontWidth=-2 FontScale=1 LineSpacing=1.2 TextWidth=29.7413 TextHeight=9.87001; points 25,26; text ['ABC 20'] font Tahoma
Shape 6 Text: AllLayers=N Layer=Top Silk LayId=0 Angle=0.5236 HorzAlign=Center VertAlign=Center TextAlign=Left Inverted=N FontVector=Y FontMono=N FontSize=12 FontSizeFloat=12 FontWidth=-2 FontScale=1 LineSpacing=1.2 TextWidth=14.73382 TextHeight=5.922; points 45,10; text ['ROT30'] font Tahoma
Shape 7 Line: AllLayers=N Layer=Bottom Silk LayId=0 LineWidth=0.25; points 27,3; 37,3
Shape 8 Arc: AllLayers=N Layer=Bottom Silk LayId=0 LineWidth=0.2; points 38,14; 42,18; 46,14
Shape 9 FillRect: AllLayers=N Layer=Bottom Silk LayId=0; points 27,14; 31,12
Shape 10 Text: AllLayers=N Layer=Bottom Silk LayId=0 Angle=0 HorzAlign=Center VertAlign=Center TextAlign=Left Inverted=N FontVector=Y FontMono=N FontSize=14 FontSizeFloat=14 FontWidth=-2 FontScale=1 LineSpacing=1.2 TextWidth=21.34563 TextHeight=6.909; points 38,26; text ['BOTTOM'] font Tahoma
Shape 11 Text: AllLayers=N Layer=Bottom Silk LayId=0 Angle=1.5708 HorzAlign=Center VertAlign=Center TextAlign=Left Inverted=N FontVector=Y FontMono=N FontSize=10 FontSizeFloat=10 FontWidth=-2 FontScale=1 LineSpacing=1.2 TextWidth=14.64323 TextHeight=4.935; points 25,8; text ['BROT90'] font Tahoma
