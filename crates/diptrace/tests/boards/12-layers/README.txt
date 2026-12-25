Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Top, Plane1 (net GND), Bottom. Copper polygons and text, a Cross 90 pour, a route keepout, mask text and polygon, silk rectangle and obround, one dimension, one static via on the plane net and one off it.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

Drilled (Through.drl): V1 8 24 (GND, the plane's net), V2 14 24 (SIG), J1 33.73 20 (GND) and 36.27 20 (SIG).
"2 - Plane1.gbr" (FileFunction Copper,L2,Inr) holds only flashes of the four pads at their pad size and the Plane1
polygon: no plane fill, no anti-pads, no thermals, and on-net and off-net holes look the same. Nothing in it says it
is a negative. Do not use it as evidence of the plane's connections.
The route keepout is in no Gerber file.
The dimension was saved with XD=0 (we wrote 25), ArrowSize="1" (we wrote Size="1.5") and an empty PointerText.

Holes in the drill files of b12 (X Y diameter, mm):
  Through.drl: 8.00 24.00 0.5
  Through.drl: 14.00 24.00 0.5
  Through.drl: 33.73 20.00 1.0
  Through.drl: 36.27 20.00 1.0
Via marks in the file that are NOT drilled: none (the file has 2 via marks)

File b12.dipxml: DipTrace 5.3.5.1, Units=mm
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
Plane layer 1 is on net 0
Net class 0 Default: width=0.3 clearance=0.2
Components (angle stored in radians):
  Id=0 J1 TWO_THT at 35 20 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1.27 0 angle=0.00 deg; on board 33.7300 20.0000; net 0; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
    pad 2 (2) in pattern at 1.27 0 angle=0.00 deg; on board 36.2700 20.0000; net 1; Through Shape=Ellipse Width=1.8 Height=1.8 XOff=0 YOff=0 holetype=Round hole=1
  Id=1 R1 TWO_SMD at 15 10 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1 0 angle=0.00 deg; on board 14.0000 10.0000; net -1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pad 2 (2) in pattern at 1 0 angle=0.00 deg; on board 16.0000 10.0000; net 1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pattern Line on Top Silk width=0.15: -2,1.2; 2,1.2
    pattern Line on Top Silk width=0.15: -2,-1.2; -2,0.5
  Id=2 V1 VIA at 8 24 angle=0.0000 deg side=(none written) flip=N type=Via
    static via: ViaStyle=0 net=0
  Id=3 V2 VIA at 14 24 angle=0.0000 deg side=(none written) flip=N type=Via
    static via: ViaStyle=0 net=1
Nets:
  0 GND class=0 pads(comp.pad)=
  1 SIG class=0 pads(comp.pad)=1.2,0.2
    trace 0 from Pad 1.2 to Pad 0.2
      X=16 Y=10 Lay=0 Width=0.5
      X=36.27 Y=10 Lay=0 Width=0.5
      X=36.27 Y=20 Lay=0 Width=0.5
Copper pour: Id=0 NetId=0 Lay=2 Priority=0 Poured=Y Type=Cross 90 Clearance=0.3 UseNetClearance=N BoardClearance=0.5 LineWidth=0.3 LineSpacing=1 MinimumArea=0 Spoke=4 spoke SpokeWidth=0.4 ViaDirect=Y SMD_Separate=N SMD_Spoke=4 spoke SMD_SpokeWidth=0.4 RatlineMode=Automaticaly SnapToBoard=N IslandRegion=N IslandInternal=N IslandConnection=N RegionsDone=Y
  outline: 3,3; 20,3; 20,18; 3,18
Dimension: Id=0 Type=Horizontal X1=0 Y1=0 X2=50 Y2=0 XD=0 YD=-3 Layer=Top Silk NonSignal=0 Angle=0 ArrowSize=1 ExternalRadius=1 Units=Common ShowUnits=Y Connected1=-1 Object1=0 SubObject1=0 Point1=0 Connected2=-1 Object2=0 SubObject2=0 Point2=0 FontVector=Y FontMono=N FontSize=10 FontSizeFloat=10 FontWidth=-2 FontScale=1 TextWidth=2.07677 TextHeight=4.935
Shape 0 Polygon: AllLayers=N Layer=Signal/Plane LayId=0 NetId=1; points 20,22; 26,22; 26,27; 20,27
Shape 1 Text: AllLayers=N Layer=Signal/Plane LayId=0 Angle=0 HorzAlign=Center VertAlign=Center TextAlign=Left Inverted=N FontVector=Y FontMono=N FontSize=12 FontSizeFloat=12 FontWidth=-2 FontScale=1 LineSpacing=1.2 TextWidth=13.25809 TextHeight=5.922; points 43,26; text ['CU 12'] font Tahoma
Shape 2 Polygon: AllLayers=N Layer=Route Keepout LayId=0; points 22,2; 28,2; 28,6; 22,6
Shape 3 Text: AllLayers=N Layer=Top Mask LayId=0 Angle=0 HorzAlign=Center VertAlign=Center TextAlign=Left Inverted=N FontVector=Y FontMono=N FontSize=12 FontSizeFloat=12 FontWidth=-2 FontScale=1 LineSpacing=1.2 TextWidth=12.04401 TextHeight=5.922; points 34,4; text ['MASK'] font Tahoma
Shape 4 Polygon: AllLayers=N Layer=Top Mask LayId=0 LineWidth=0.2; points 40,2; 46,2; 43,7
Shape 5 Rectangle: AllLayers=N Layer=Top Silk LayId=0 LineWidth=0.2; points 40,14; 46,11
Shape 6 Obround: AllLayers=N Layer=Top Silk LayId=0 LineWidth=0.2; points 40,19; 48,16
Shape 7 Polygon: AllLayers=N Layer=Signal/Plane LayId=1 NetId=1; points 28,22; 32,22; 32,27; 28,27
