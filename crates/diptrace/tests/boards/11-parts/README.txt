Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Free pad, fiducial, 0402 pads in a part rotated 45 degrees on top and on the bottom, pads rotated 90 inside a part rotated 30, a bottom-side pad in a top part, footprint silk and courtyard graphics, a pad with Terminals, and ellipse, Corner=25 and D-shape pads.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

Gerber outlines (Top copper unless said otherwise; 1 - Top.gbr uses aperture macros for the odd shapes)
  E1 pad 1, Ellipse Width=3 Height=2: a true ellipse, semi-axes 1.5 x 1.0 (20-point polygon), not a slot.
  E1 pad 2, Rectangle 2 x 1 Corner=25: corner radius 0.25, that is Corner is a PERCENT of the shorter side.
  E1 pad 3, D-shape Width=1.2 Height=2: flat end at -Y, straight sides up to y=+0.4, half circle of radius 0.6 at +Y.
  T1 pad with two Terminals: only the 2 x 1.8 MainStack is in the copper, mask and paste files; the Terminals are not.
  D1 pad 2 (Side="Bottom" in a top part): on the Bottom layer at 11.4 20 (not mirrored).
  Fiducial: copper circle 1.0, mask opening 1.1, paste 0.9. The keepout diameter 2 is in none of the three.
  Mask openings are the pad plus 0.05 per side, paste the pad minus 0.05 per side.
The only drilled hole is T1 at 36 20 (0.8). Reference designators are on silk for every part by default
(RefDesGlobal SilkShow="Show"), so Show on S1 changes nothing visible.
The input's format has no separate bottom or inner pad shape, so none could be tried.

Holes in the drill files of b11 (X Y diameter, mm):
  Through.drl: 36.00 20.00 0.8
Via marks in the file that are NOT drilled: none (the file has 0 via marks)

File b11.dipxml: DipTrace 5.3.5.1, Units=mm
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
  Id=0 C1 CHIP0402 at 10 8 angle=45.0001 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -0.5 0 angle=0.00 deg; on board 9.6464 7.6464; net 0; Surface Shape=Rectangle Width=0.6 Height=0.5 Corner=0
    pad 2 (2) in pattern at 0.5 0 angle=0.00 deg; on board 10.3536 8.3536; net -1; Surface Shape=Rectangle Width=0.6 Height=0.5 Corner=0
  Id=1 C2 CHIP0402 at 22 8 angle=45.0001 deg side=Bottom flip=Y type=part
    pad 1 (1) in pattern at -0.5 0 angle=0.00 deg; on board 22.3536 8.3536; net -1; Surface Shape=Rectangle Width=0.6 Height=0.5 Corner=0
    pad 2 (2) in pattern at 0.5 0 angle=0.00 deg; on board 21.6464 7.6464; net -1; Surface Shape=Rectangle Width=0.6 Height=0.5 Corner=0
  Id=2 D1 SIDES at 10 20 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1.4 0 angle=0.00 deg; on board 8.6000 20.0000; net -1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pad 2 (2) in pattern at 1.4 0 angle=0.00 deg; on board 11.4000 20.0000; net -1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0 PAD SIDE=Bottom
  Id=3 E1 SHAPES at 14 26 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -4 0 angle=0.00 deg; on board 10.0000 26.0000; net -1; Surface Shape=Ellipse Width=3 Height=2
    pad 2 (2) in pattern at 0 0 angle=0.00 deg; on board 14.0000 26.0000; net -1; Surface Shape=Rectangle Width=2 Height=1 Corner=25
    pad 3 (3) in pattern at 4.9 0 angle=0.00 deg; on board 18.9000 26.0000; net -1; Surface Shape=D-shape Width=1.2 Height=2
  Id=4 FM1 FIDUCIAL at 44 22 angle=0.0000 deg side=Top flip=N type=Fiducial
    pad 1 (1) in pattern at 0 0 angle=0.00 deg; on board 44.0000 22.0000; net -1; Surface Shape=Fiducial Width=1
  Id=5 P1 FREEPAD at 44 8 angle=0.0000 deg side=Top flip=N type=Pad
    pad 1 (1) in pattern at 0 0 angle=0.00 deg; on board 44.0000 8.0000; net 0; Surface Shape=Ellipse Width=1.6 Height=1.6
  Id=6 Q1 ROT90 at 34 8 angle=30.0001 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -2 0 angle=90.00 deg; on board 32.2680 7.0000; net -1; Surface Shape=Rectangle Width=1.6 Height=0.6 Corner=0
    pad 2 (2) in pattern at 2 0 angle=90.00 deg; on board 35.7320 9.0000; net -1; Surface Shape=Rectangle Width=1.6 Height=0.6 Corner=0
  Id=7 S1 SILKY at 24 20 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at -1 0 angle=0.00 deg; on board 23.0000 20.0000; net -1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pad 2 (2) in pattern at 1 0 angle=0.00 deg; on board 25.0000 20.0000; net -1; Surface Shape=Rectangle Width=1.2 Height=1.4 Corner=0
    pattern Rectangle on Top Courtyard width=0.1: -4,-3; 4,3
    pattern FillRect on Top Silk width=None: -3,-2; -2,-1
    pattern Obround on Top Silk width=0.15: 1.4,2; 3,1
    pattern Arc on Top Silk width=0.15: -3,2; -2,1; -1,2
    pattern Text on Top Silk width=None: 0,-2
  Id=8 T1 TERM at 36 20 angle=0.0000 deg side=Top flip=N type=part
    pad 1 (1) in pattern at 0 0 angle=0.00 deg; on board 36.0000 20.0000; net -1; Through Shape=Rectangle Width=2 Height=1.8 XOff=0 YOff=0 Corner=0 holetype=Round hole=0.8 terminal[Shape=Ellipse X=1.6 Y=0 Angle=0 Width=0.8 Height=0.8] terminal[Shape=Rectangle X=-1.6 Y=0.4 Angle=0.5236 Width=1 Height=0.5 Corner=0]
Nets:
  0 NET1 class=0 pads(comp.pad)=
