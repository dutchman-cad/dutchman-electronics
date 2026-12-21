# KiCad board output

We write a deterministic KiCad 10 board outline with exact lines, circular arcs,
circles, and cutouts. We also write nominal thickness and supported two- and
four-layer physical stacks. We validate before encoding and report every excluded field.
We also write named nets and fixed-width line and circular copper routes.
We write known circular through vias on two-copper-layer boards with their drills,
spans, and named nets. The `.kicad_pro` file, blind vias, buried vias, footprints,
and pads remain outside this envelope.
