"""Minimal named STEP assembly reader from our comparison harness."""
from OCP.STEPCAFControl import STEPCAFControl_Reader
from OCP.TDocStd import TDocStd_Document
from OCP.TCollection import TCollection_ExtendedString
from OCP.XCAFDoc import XCAFDoc_DocumentTool
try:
    from OCP.collections import Sequence_TDF_Label as Seq
except ImportError:
    from OCP.TDF import TDF_LabelSequence as Seq
from OCP.TDF import TDF_Label
from OCP.TDataStd import TDataStd_Name
from OCP.TopAbs import TopAbs_FACE, TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer
from OCP.GProp import GProp_GProps
from OCP.BRepGProp import BRepGProp




def label_name(l):
    a = TDataStd_Name()
    if l.FindAttribute(TDataStd_Name.GetID_s(), a):
        return a.Get().ToExtString()
    return ""


class Step:
    """A STEP file read with assembly names."""

    def __init__(self, path):
        self.doc = TDocStd_Document(TCollection_ExtendedString("d"))
        r = STEPCAFControl_Reader()
        r.SetNameMode(True)
        if not r.ReadFile(path) == 1 or not r.Transfer(self.doc):
            raise RuntimeError("cannot read " + path)
        self.st = XCAFDoc_DocumentTool.ShapeTool_s(self.doc.Main())

    def free(self):
        fs = Seq()
        self.st.GetFreeShapes(fs)
        return [fs.Value(i) for i in range(1, fs.Length() + 1)]

    def children(self, l):
        ch = Seq()
        self.st.GetComponents_s(l, ch)
        return [ch.Value(i) for i in range(1, ch.Length() + 1)]

    def referred(self, l):
        ref = TDF_Label()
        self.st.GetReferredShape_s(l, ref)
        return ref

    def shape(self, l):
        return self.st.GetShape_s(l)

def solids(shape):
    e, out = TopExp_Explorer(shape, TopAbs_SOLID), []
    while e.More():
        out.append(e.Current())
        e.Next()
    return out


def volume(shape):
    p = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, p)
    return p


