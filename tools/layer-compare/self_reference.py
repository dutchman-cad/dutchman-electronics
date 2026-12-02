#!/usr/bin/env python3
"""Write package overlays as STEP for a round-trip check, not exporter validation.

Usage: python3 self_reference.py PACKAGE OUTPUT.step
Only the compared coats are included; package board.step is substrate only.
"""
import json
from pathlib import Path
import sys
from OCP.BRep import BRep_Builder
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakePolygon, BRepBuilderAPI_MakeFace
from OCP.BRepPrimAPI import BRepPrimAPI_MakePrism
from OCP.gp import gp_Pnt, gp_Vec
from OCP.TopoDS import TopoDS_Compound
from OCP.STEPControl import STEPControl_Writer, STEPControl_AsIs
from layers import BAND_MAPPING


def write(package, target):
    manifest = json.loads((Path(package) / "manifest.json").read_text())
    builder, compound = BRep_Builder(), TopoDS_Compound()
    builder.MakeCompound(compound)
    for overlay in manifest["overlays"]:
        if (overlay["kind"], overlay["side"]) not in BAND_MAPPING or "finish" in overlay:
            continue
        for area in overlay["areas"]:
            def wire(points):
                polygon = BRepBuilderAPI_MakePolygon()
                for x, y in points:
                    polygon.Add(gp_Pnt(x, y, overlay["z"]))
                polygon.Close()
                return polygon.Wire()
            # Normalize winding so inner rings remain holes.
            from shapely.geometry import Polygon
            from shapely.geometry.polygon import orient
            polygon = orient(Polygon(area["outer"], area["holes"]))
            face = BRepBuilderAPI_MakeFace(wire(list(polygon.exterior.coords)[:-1]))
            for hole in polygon.interiors:
                face.Add(wire(list(hole.coords)[:-1]))
            shape = face.Face()
            thickness = overlay.get("thickness") or 0
            if thickness:
                direction = -1 if overlay["side"] == "bottom" else 1
                shape = BRepPrimAPI_MakePrism(shape, gp_Vec(0, 0, direction * thickness)).Shape()
            builder.Add(compound, shape)
    writer = STEPControl_Writer()
    writer.Transfer(compound, STEPControl_AsIs)
    if writer.Write(str(target)) != 1:
        raise RuntimeError("cannot write reference STEP")


if __name__ == "__main__":
    write(*sys.argv[1:])
