# KiCad board output

We write a deterministic KiCad 10 board outline with exact lines, circular arcs,
circles, and cutouts. We also write nominal thickness and supported two- and
four-layer physical stacks. We validate before encoding and report every excluded field.
We also write named nets and fixed-width line and circular copper routes.
The `.kicad_pro` file, vias, footprints, and pads remain outside this envelope.
