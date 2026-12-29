Altium's own Gerber output for our test boards (Altium Designer 26.12.2, File > Fabrication
Outputs > Gerber Files, millimeters, 4.4 format), to check what the reader draws against Altium.

plane-polygon-connect.GP1
    Layer 1 (the GND plane) of tests/boards/plane-polygon-connect.PcbDoc, exported on 2026-11-28
    from a copy of the committed board, which was closed without saving. Only Layer 1 was added
    to Altium's default layer choice; the other files were not kept. The file is negative
    (TF.FilePolarity,Negative): every flash is a hole in the plane copper. Its only identifier,
    the random TF.SameCoordinates GUID Altium writes, was zeroed (00000000-0000-0000-0000-
    000000000000, the same length), so nothing in it points back to the PC that made it; a privacy
    scan found nothing else.

    The three GND pads (round 1.600, plated hole 0.800) at y 25 and the rules on the board:
        R (6, 25)    plane connect Relief (the board rule: expansion 20mil, conductor 10mil,
                     4 entries): one flash of D16, aperture macro THD16, primitive 7 (thermal):
                     outer diameter 2.324, inner diameter 1.816, gap 0.254, rotation 45.
                     So the plane is cleared in a ring from radius 0.908 to 1.162 (0.254 wide),
                     interrupted by four copper spokes 0.254 wide at 45, 135, 225 and 315
                     degrees; the inner diameter is the hole plus twice the expansion
                     (0.800 + 2 x 0.508).
        D (12, 25)   plane connect Direct (rule PlaneConnect_D): no flash at all; the plane
                     copper runs into the hole, with no gap and no clearance.
        N (18, 25)   plane connect No Connect (rule PlaneConnect_N): one flash of D15, a circle
                     1.400 across: the hole plus twice the plane clearance (0.800 + 2 x 0.300),
                     no spokes.
    The rest of the file is four-layer-planes' own plane: the pull-back track D14 (1.016 wide)
    along the board edge, the GND vias' reliefs D19 (1.824 / 1.316, at (10, 10)), the GND pad's
    relief D17 (2.424 / 1.916, at (40, 10)) and clearances D18 (0.900) around the VCC via at
    (10, 20) and the free via at (35, 20).

all-features.GP1, all-features.GP2
    Layer 1 (GND) and Layer 2 (+3V3) of tests/boards/all-features.PcbDoc, exported on 2026-11-29
    from the work copy right after its two split planes were given their nets (step 14 in
    ../boards/README.txt), with Altium's default layer choice; the other files were not kept.
    Both negative. Only the random TF.SameCoordinates GUID was changed (zeroed, the same length);
    a privacy scan found nothing else. What they show:
        Layer 1   no flash at the free pad DIR (3, 8.4), whose rule PlaneConnect_DIR is Direct;
                  thermals 1.824 / 1.316 (gap 0.254, rotation 45) at the 21 GND vias and
                  2.524 / 2.016 at the GND header pins (3.5, 11.19) and (46.5, 11.19); round
                  clearances (hole + 2 x 0.508) at every other hole
        Layer 2   thermals 1.824 / 1.316 at the 8 +3V3 vias; round clearances at every other
                  hole, DIR's 1.716 and the GND vias' 1.316 among them
    Both also hold the 1.016 wide pull-back tracks along the board edge and round the cutout.

text-frames_Legend_Top.gbr
    Top Overlay of tests/boards/text-frames.PcbDoc (issue #242), exported on 2026-12-03 from the
    board before its last save, with File > Fabrication Outputs > Gerber X2 Files and Altium's
    defaults (millimeters, 0.00001 mm, %FSLAX45Y45*%); the other files were not kept. The
    TrueType letters are drawn as regions (G36/G37), the stroke font's letters as 205 strokes of
    D10, a round 0.150 aperture, so the file shows where Altium breaks the lines, how far apart
    it sets them and how it aligns them in each frame. TF.SameCoordinates, the random GUID
    Altium writes, was zeroed (the same length) and TF.MD5 recomputed over the changed file, as
    Altium computes it (every byte before the TF.MD5 line, CR and LF left out); a search for
    paths, user and computer names found nothing.

text-frames-2_Legend_Top.gbr
    Top Overlay of tests/boards/text-frames-2.PcbDoc (issue #242), exported on 2026-12-03 from
    the board before its last save, with File > Fabrication Outputs > Gerber X2 Files and
    Altium's defaults (millimeters, 0.00001 mm, %FSLAX45Y45*%); the other files were not kept.
    The TrueType letters are drawn as regions (G36/G37), the stroke font's letters as 315 strokes
    of D10, a round 0.150 aperture, so the file shows where Altium sets the lines of center and
    top justified frames and of a second text size. TF.SameCoordinates was zeroed and TF.MD5
    recomputed, as for text-frames_Legend_Top.gbr; a search for paths, user and computer names
    found nothing.

text-frames-3_Legend_Top.gbr
    Top Overlay of tests/boards/text-frames-3.PcbDoc (issue #242), exported on 2026-12-04 with
    File > Fabrication Outputs > Gerber X2 Files and Altium's defaults (millimeters, 0.00001 mm,
    %FSLAX45Y45*%); the other files were not kept. The stroke font's letters are 315 strokes of
    D10, a round 0.250 aperture (text-frames-2's seven stroke texts with the wider pen), and
    there are no regions, so the file shows how far apart Altium sets the lines with a 0.25 pen.
    TF.SameCoordinates was zeroed and TF.MD5 recomputed, as for text-frames_Legend_Top.gbr; a
    search for paths, user and computer names found nothing.

offset-pads_Copper_Signal_Top.gbr, offset-pads_Copper_Signal_Bot.gbr, offset-pads_PTH_Drill.gbr
    Both copper layers and the plated holes of tests/boards/offset-pads.PcbDoc (issue #574),
    exported on 2026-12-28 with File > Fabrication Outputs > Gerber X2 Files and Altium's defaults
    (millimeters, 0.00001 mm, %FSLAX45Y45*%); the other files were not kept. Each pad is one
    flash at the center of its copper, and each hole one flash at the pad's position.
    TF.SameCoordinates was zeroed and TF.MD5 recomputed, as for text-frames_Legend_Top.gbr; a
    search for paths, user and computer names found nothing.

offset-pads.TXT
    The same board's holes from File > Fabrication Outputs > NC Drill Files, exported on
    2026-12-28: millimeters, 4:4, trailing zeros suppressed, relative origin, one file for all
    holes. Unchanged; the same search found nothing.
