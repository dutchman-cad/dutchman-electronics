Original test data made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

(The line above covers every file in this folder.)

altium-all-features: Altium's fab outputs of our all-features board
=====================================================================

The board is crates/altium-pcbdoc/tests/boards/all-features.PcbDoc as on origin/main 7416e53
(README steps 1 to 15 there; the board file last changed in ba2942d), our own CC0 board. A file copy of it was opened in Altium
Designer 26.12.2 through a file copy of all-features.PrjPcb (so with the project parameters
PCBNumber DN-0001 and BoardRevision A), exported on 2026-12-03, and closed without saving. (The first export, of steps 1 to 14, was
made the same way on 2026-11-29; this one replaced it, so step 15's pads OCT, RND and SQH are
in the files too.) Only
the files listed below were kept; Altium's reports (.REP, .EXTREP, .DRR, .LDP, .apr,
-macro.APR_LIB, Status Report.Txt) were not.

Export settings
---------------

File > Fabrication Outputs > Gerber X2 Files, all of Altium's defaults, unchanged:
    Units                 Millimeters
    Decimal               0.00001 mm (the finest Altium offers; the files say %FSLAX45Y45*%,
                          so 4.5, not 4.6)
    Outputs               *.gbr (file names by layer function)
    Others                Include unconnected mid-layer pad: on; Generate Reports: on; Merge
                          regions and pads inside Footprint: off
    Layers to plot        Board Outline (Gerber Board Profile), the four copper layers (Top
                          Layer, Layer 1, Layer 2, Bottom Layer), Top and Bottom Overlay, Top
                          and Bottom Solder, Top and Bottom Paste; no mechanical layer, no
                          Keep-Out layer (the profile comes from the board shape)
    Advanced              aperture tolerances plus and minus 0.00013mm, plotter Unsorted
                          (raster), File Subject Autodetect, no file comment, Optimize change
                          location commands: on, Generate DRC Rules export file: off
Altium also wrote the drill maps as X2 Gerber files (all-features_PTH_Drill.gbr and
all-features_NPTH_Drill.gbr) with this export.

File > Fabrication Outputs > NC Drill Files (Excellon):
    Units                 Millimeters, format 4:4 (0.1 um)
    Zeroes                Suppress trailing zeroes (the file says METRIC,LZ)
    Coordinates           Reference to relative origin (the board origin is the outline's
                          lower-left corner, so the same as absolute here)
    Other                 Optimize change location commands: on; Generate separate NC Drill
                          files for plated & non-plated holes: on; Use drilled slot command
                          (G85): on; separate files for via features, board edge rout paths,
                          EIA binary file and additional tools by drill symbols: off

No Gerber job file (.gbrjob): Altium 26.12.2's Gerber X2 output does not write one (neither
dialog offers it, and Altium's Gerber X2 module holds no job-file code).

The files
---------
    file                                  .FileFunction               polarity
    all-features_Profile.gbr              Profile,NP                  Positive
    all-features_Copper_Signal_Top.gbr    Copper,L1,Top,Signal        Positive
    all-features_Copper_Plane_1.gbr       Copper,L2,Inr,Plane         Negative  (GND)
    all-features_Copper_Plane_2.gbr       Copper,L3,Inr,Plane         Negative  (+3V3)
    all-features_Copper_Signal_Bot.gbr    Copper,L4,Bot,Signal        Positive
    all-features_Legend_Top.gbr           Legend,Top                  Positive
    all-features_Legend_Bot.gbr           Legend,Bot                  Positive
    all-features_Soldermask_Top.gbr       Soldermask,Top              Negative
    all-features_Soldermask_Bot.gbr       Soldermask,Bot              Negative
    all-features_Paste_Top.gbr            Paste,Top                   Positive
    all-features_Paste_Bot.gbr            Paste,Bot                   Positive
    all-features_PTH_Drill.gbr            Plated,1,4,PTH,Drill        Positive
    all-features_NPTH_Drill.gbr           NonPlated,1,4,NPTH,Drill    Positive
    all-features-RoundHoles-Plated.TXT    Excellon, ;TYPE=PLATED, Top Layer to Bottom Layer
    all-features-SlotHoles-Plated.TXT     Excellon, ;TYPE=PLATED, slots by G85
    all-features-SquareHoles-Plated.TXT   Excellon, ;TYPE=PLATED, SQH's square hole
Every Gerber file is mm, %FSLAX45Y45*%, Board_Origin=0|0, %TF.Part,Single*%, and carries
%TF.GenerationSoftware,Altium Limited,Altium Designer,26.12.2 (9)*% and a %TF.MD5 checksum.
Altium splits the plated holes into three Excellon files by hole shape, 62 holes in all:
    RoundHoles   six round tools: 0.300 (45 holes), 0.600 (1), 0.700 (1), 0.800 (2),
                 1.000 (8) and 3.200 (2)
    SlotHoles    one tool, 0.600: OCT's and RND's slots, each a G85 from (28.0172, 8.4172) to
                 (28.5828, 8.9828) and from (33.8172, 6.4172) to (34.3828, 6.9828)
    SquareHoles  one tool, 0.700: SQH at (39.6, 4.9). The file gives only a round tool of the
                 square's side; the drill map (all-features_PTH_Drill.gbr) draws it as
                 R,0.70000X0.70000 with the attribute "Pad Free-SQH (39.6mm,4.9mm)". Our reader
                 takes holes from the Excellon files and makes SQH's hole square from that
                 flash (same plating, same centre, side equal to the tool).
The board has no non-plated hole, so Altium wrote no non-plated Excellon file;
all-features_NPTH_Drill.gbr holds only the round board cutout (center 46.500, 5.500, radius
1.500) as a region.

What was changed for privacy
----------------------------
- %TF.SameCoordinates, a random GUID Altium writes into every Gerber file (the same in all 13),
  was overwritten with 00000000-0000-0000-0000-000000000000 (the same length).
- %TF.MD5 was then recomputed in each Gerber file, so the checksums stay true. Altium's MD5
  is over every byte before the %TF.MD5 line with CR and LF left out (checked against all 13
  files as Altium wrote them).
Nothing else was changed. The files hold no TF.ProjectId, no TF.CreationDate, no path, no user
or computer name and no licence ID; the Excellon file has no date or path in its header. A
search of every file for the Windows user name, the e-mail domain, Users, E:\, C:\ and the
Altium install ID found nothing, and our privacy scan found nothing in any file.
