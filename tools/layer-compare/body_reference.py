#!/usr/bin/env python3
"""Write our package as a named STEP assembly for body comparison self-checks."""
import json
from pathlib import Path
import sys
from OCP.STEPCAFControl import STEPCAFControl_Writer
from OCP.STEPControl import STEPControl_AsIs
from OCP.TDocStd import TDocStd_Document
from OCP.TCollection import TCollection_ExtendedString
from OCP.XCAFDoc import XCAFDoc_DocumentTool
from OCP.TDataStd import TDataStd_Name
from OCP.BRep import BRep_Builder
from OCP.TopoDS import TopoDS_Compound
from OCP.TopLoc import TopLoc_Location
from OCP.gp import gp_Trsf
import step_support as c


def write(package, target):
    root = Path(package)
    manifest = json.loads((root / 'manifest.json').read_text())
    doc = TDocStd_Document(TCollection_ExtendedString('bodies'))
    tool = XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())
    compound = TopoDS_Compound()
    BRep_Builder().MakeCompound(compound)
    assembly = tool.AddShape(compound, True)
    models = {m['id']: m['file'] for m in manifest['models']}
    for part in manifest['parts']:
        if part['name'] == 'Plating':
            continue
        step = c.Step(str(root / models[part['model']]))
        builder, shape = BRep_Builder(), TopoDS_Compound()
        builder.MakeCompound(shape)
        for label in step.free():
            builder.Add(shape, step.shape(label))
        definition = tool.AddShape(shape, False)
        TDataStd_Name.Set_s(definition, TCollection_ExtendedString(part['name']))
        transform = gp_Trsf()
        transform.SetValues(*(v for row in part['transform'] for v in row))
        instance = tool.AddComponent(assembly, definition, TopLoc_Location(transform))
        TDataStd_Name.Set_s(instance, TCollection_ExtendedString(part['name']))
    tool.UpdateAssemblies()
    writer = STEPCAFControl_Writer()
    writer.SetNameMode(True)
    if not writer.Transfer(doc, STEPControl_AsIs) or writer.Write(str(target)) != 1:
        raise RuntimeError('cannot write body self-reference')


if __name__ == '__main__':
    write(*sys.argv[1:])
