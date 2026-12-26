Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Made with DipTrace Freeware 5.3.5.1 (64-bit), PCB Layout.
Where RefDes and Value are printed on silk: 19 two-pad parts, two files that differ only in the global CompRotate (b15r = Y, b15n = N). Global RefDes SilkShow=Show, the rest Hide; font size 5, vector.

Numbers below are the ones DipTrace wrote when it saved the board. Pad and hole positions marked "on board" are
computed from them (bottom side: mirror X, then rotate counter-clockwise; checked in the program on 04-bottom).
X right, Y up, origin at the outline's lower left corner. Each .png is the program's screen for that board.

Holes in the drill files of b15n (X Y diameter, mm):
Via marks in the file that are NOT drilled: none (the file has 0 via marks)

Holes in the drill files of b15r (X Y diameter, mm):
Via marks in the file that are NOT drilled: none (the file has 0 via marks)

Per part, measured from TopSilk.gbr / BottomSilk.gbr (input/measure15.py): the box of the text's strokes (pen
centers: min x, min y, max x, max y) and how it reads seen from the top (angle counter-clockwise; "mirrored" =
mirrored left-right, then turned by the angle). DipTrace saved Align, Horz, Vert, X, Y and Angle of every marking
exactly as we wrote them.

b15r (CompRotate=Y)
  ref   part X Y  angle side    Align    Horz   Vert    X  Y  text angle | box                          | reads
  F1     8 44    0 Top    Position Center Center  3  2    0 |  10.256  45.350  11.744  46.626 | 0
  F4    20 44   90 Top    Position Center Center  3  2    0 |  17.374  45.953  18.650  48.047 | 90
  F7    32 44   30 Top    Position Center Center  3  2    0 |  32.405  46.161  34.277  48.281 | 30
  F11   44 44    0 Bottom Position Center Center  3  2    0 |  45.908  45.350  48.092  46.626 | 0 mirrored
  F14   56 44   90 Bottom Position Center Center  3  2    0 |  53.374  45.605  54.650  48.395 | 90 mirrored
  F17    8 32    0 Top    Position Left   Bottom  3  2    0 |  11.098  34.584  13.828  35.860 | 0
  F41   20 32    0 Top    Position Right  Top     3  2    0 |  20.112  32.116  22.902  33.392 | 0
  F44   32 32    0 Top    Position Center Center  3  2   90 |  34.374  32.302  35.650  35.698 | 90
  F47   44 32  180 Top    Position Center Center  3  2   90 |  40.350  28.332  41.626  31.668 | 270
  F71   56 32    0 Top    Top      Center Center  0  0    0 |  54.635  33.784  57.365  35.060 | 0
  F74    8 20    0 Top    Bottom   Center Center  0  0    0 |   6.332  16.916   9.668  18.192 | 0
  F77   20 20    0 Top    Left     Center Center  0  0    0 |  16.140  18.362  17.416  21.638 | 90
  F111  32 20    0 Top    Right    Center Center  0  0    0 |  34.584  18.560  35.860  21.440 | 270
  F114  44 20    0 Top    Center   Center Center  0  0    0 |  42.256  19.350  45.744  20.626 | 0
  F117  56 20    0 Top    Auto     Center Center  0  0    0 |  54.287  21.784  57.713  23.060 | 0
  F141   8  8    0 Top    Corner   Center Center  0  0    0 |  10.098   9.784  13.585  11.060 | 0
  F144  20  8   90 Top    Top      Center Center  0  0    0 |  16.940   5.953  18.216  10.047 | 90
  F147  32  8   90 Top    Bottom   Center Center  0  0    0 |  33.808   5.983  35.084  10.017 | 90
  F171 (value LF14)  44  8    0 Top    Position Center Center  0 -2    0 |  42.044   5.350  45.956   6.626 | 0

b15n (CompRotate=N)
  ref   part X Y  angle side    Align    Horz   Vert    X  Y  text angle | box                          | reads
  F1     8 44    0 Top    Position Center Center  3  2    0 |  10.256  45.350  11.744  46.626 | 0
  F4    20 44   90 Top    Position Center Center  3  2    0 |  21.953  45.350  24.047  46.626 | 0
  F7    32 44   30 Top    Position Center Center  3  2    0 |  33.983  45.350  36.017  46.626 | 0
  F11   44 44    0 Bottom Position Center Center  3  2    0 |  45.908  45.350  48.092  46.626 | 0 mirrored
  F14   56 44   90 Bottom Position Center Center  3  2    0 |  57.605  45.350  60.395  46.626 | 0 mirrored
  F17    8 32    0 Top    Position Left   Bottom  3  2    0 |  11.098  34.584  13.828  35.860 | 0
  F41   20 32    0 Top    Position Right  Top     3  2    0 |  20.112  32.116  22.902  33.392 | 0
  F44   32 32    0 Top    Position Center Center  3  2   90 |  34.374  32.302  35.650  35.698 | 90
  F47   44 32  180 Top    Position Center Center  3  2   90 |  46.374  32.332  47.650  35.668 | 90
  F71   56 32    0 Top    Top      Center Center  0  0    0 |  54.635  33.784  57.365  35.060 | 0
  F74    8 20    0 Top    Bottom   Center Center  0  0    0 |   6.332  16.916   9.668  18.192 | 0
  F77   20 20    0 Top    Left     Center Center  0  0    0 |  16.140  18.362  17.416  21.638 | 90
  F111  32 20    0 Top    Right    Center Center  0  0    0 |  34.584  18.560  35.860  21.440 | 270
  F114  44 20    0 Top    Center   Center Center  0  0    0 |  42.256  19.350  45.744  20.626 | 0
  F117  56 20    0 Top    Auto     Center Center  0  0    0 |  54.287  21.784  57.713  23.060 | 0
  F141   8  8    0 Top    Corner   Center Center  0  0    0 |  10.098   9.784  13.585  11.060 | 0
  F144  20  8   90 Top    Top      Center Center  0  0    0 |  17.953  10.584  22.047  11.860 | 0
  F147  32  8   90 Top    Bottom   Center Center  0  0    0 |  29.983   4.116  34.017   5.392 | 0
  F171 (value LF14)  44  8    0 Top    Position Center Center  0 -2    0 |  42.044   5.350  45.956   6.626 | 0

What it shows:
  CompRotate=Y, Align=Position: the X Y offset turns with the part; on the bottom it is NOT mirrored (F11 is at +3 +2),
  only the glyphs are. Part angle and marking angle add up (F47: 180 + 90 reads 270).
  CompRotate=N: offset and text ignore the part angle; the marking's own Angle still applies (F44, F47).
  Position with Horz/Vert: the anchor is at part + (X, Y); Left/Bottom puts the text right of and above it,
  Right/Top left of and below it, with a small margin.