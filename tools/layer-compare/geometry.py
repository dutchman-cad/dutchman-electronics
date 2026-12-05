"""OpenCascade measurements adapted from our layer comparison harness."""
import json
import math
import os
from collections import defaultdict

import step_support as c
from shapely.geometry import Polygon
import numpy as np
import shapely
from shapely.ops import unary_union
from OCP.TopAbs import TopAbs_FACE, TopAbs_SOLID, TopAbs_WIRE, TopAbs_EDGE, TopAbs_REVERSED
from OCP.TopExp import TopExp_Explorer, TopExp
try:
    from OCP.collections import IndexedMap_TopoDS_Shape_TopTools_ShapeMapHasher as TopTools_IndexedMapOfShape
except ImportError:
    from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.BRepAdaptor import BRepAdaptor_Surface, BRepAdaptor_Curve
from OCP.GeomAbs import GeomAbs_Plane, GeomAbs_Circle
from OCP.BRepTools import BRepTools, BRepTools_WireExplorer
from OCP.GCPnts import GCPnts_QuasiUniformDeflection
from OCP.Bnd import Bnd_Box
from OCP.BRepBndLib import BRepBndLib
from OCP.TopoDS import TopoDS as _TopoDS, TopoDS_Compound


class TopoDS:
    """OCP exposes downcasts with or without the static-method suffix."""
    Face = getattr(_TopoDS, "Face", None) or _TopoDS.Face_s
    Wire = getattr(_TopoDS, "Wire", None) or _TopoDS.Wire_s
    Edge = getattr(_TopoDS, "Edge", None) or _TopoDS.Edge_s

from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRep import BRep_Builder

TOL_AREA, TOL_VOL, TOL_Z = 0.5, 0.5, 0.01
TOL_EDGE = 0.01
EDGE_STEP = 0.001
# text cells: mean boundary offset (our unit tests use 0.002 mm) and worst offset
TOL_TEXT_MEAN, TOL_TEXT_MAX = 0.002, 0.01
DEFL = 0.0005


def edge_distances(a, b):
    """Two-sided boundary distances, on the tessellated boundaries, including hole rings.
    The maximum is refined to a certified 0.0000001 mm error bound.
    P99 uses equal arc-length samples, independently in both directions.
    Empty/nonempty comparisons have no finite distance (JSON null).
    """
    if a is None or b is None or a.is_empty or b.is_empty:
        return (0.0, 0.0) if (a is None or a.is_empty) and (b is None or b.is_empty) else (None, None)
    boundaries = (a.boundary, b.boundary)
    maxima, percentiles, witnesses = [], [], []
    for source, target in (boundaries, boundaries[::-1]):
        segments = []
        for line in shapely.get_parts(target):
            xy = shapely.get_coordinates(line)
            segments.extend(shapely.linestrings(np.stack((xy[:-1], xy[1:]), axis=1)))
        tree = shapely.STRtree(segments)
        def distances_to_target(points):
            return tree.query_nearest(points, return_distance=True, all_matches=False)[1]
        # Certified Lipschitz refinement of the maximum on each boundary segment.
        # distance-to-a-set is 1-Lipschitz: endpoint distances da, db bound the
        # maximum on a segment of length l by (da + db + l)/2.
        coords = shapely.get_coordinates(source)
        vertex_dist = np.concatenate([
            distances_to_target(shapely.points(coords[i:i+100000]))
            for i in range(0, len(coords), 100000)])
        lower = float(np.max(vertex_dist))
        witness = coords[int(np.argmax(vertex_dist))]
        aa, bb, da, db = [], [], [], []
        offset = 0
        for line in shapely.get_parts(source):
            xy = shapely.get_coordinates(line)
            ds = vertex_dist[offset:offset+len(xy)]
            offset += len(xy)
            aa.append(xy[:-1]); bb.append(xy[1:])
            da.append(ds[:-1]); db.append(ds[1:])
        aa, bb, da, db = map(np.concatenate, (aa, bb, da, db))
        while len(aa):
            length = np.linalg.norm(bb-aa, axis=1)
            nearest = tree.query_nearest(shapely.points(aa), all_matches=False)[1]
            # A target line segment is convex, so endpoint distances to that
            # same segment bound the whole source interval without subdivision.
            convex_upper = np.maximum(da, shapely.distance(shapely.points(bb), tree.geometries[nearest]))
            upper = np.minimum((da+db+length)/2, convex_upper)
            keep = upper > lower + 0.0000001
            aa, bb, da, db = aa[keep], bb[keep], da[keep], db[keep]
            if not len(aa):
                break
            mid = (aa+bb)/2
            dm = distances_to_target(shapely.points(mid))
            if float(np.max(dm)) > lower:
                lower = float(np.max(dm))
                witness = mid[int(np.argmax(dm))]
            aa, bb = np.concatenate((aa, mid)), np.concatenate((mid, bb))
            da, db = np.concatenate((da, dm)), np.concatenate((dm, db))
        maxima.append(lower)
        point = shapely.Point(witness)
        nearest = tree.query_nearest(point, all_matches=False)[0]
        foot = shapely.ops.nearest_points(point, tree.geometries[nearest])[1]
        witnesses.append(dict(direction="reference to module" if not witnesses else "module to reference", source=list(witness), target=list(foot.coords[0]), distance_mm=lower))
        distances = []
        for line in shapely.get_parts(source):
            count = max(1, math.ceil(line.length / EDGE_STEP))
            for i in range(0, count, 100000):
                at = (np.arange(i, min(i+100000, count)) + 0.5) * line.length / count
                distances.append(distances_to_target(shapely.line_interpolate_point(line, at)))
        percentiles.append(float(np.percentile(np.concatenate(distances), 99)))
    edge_distances.worst = witnesses[int(np.argmax(maxima))]
    return max(maxima), max(percentiles)


def bbox(shape):
    b = Bnd_Box()
    BRepBndLib.AddOptimal_s(shape, b, False, False)
    a, z = b.CornerMin(), b.CornerMax()
    return a.X(), a.Y(), a.Z(), z.X(), z.Y(), z.Z()


def faces_of(shape):
    e, out = TopExp_Explorer(shape, TopAbs_FACE), []
    while e.More():
        out.append(e.Current())
        e.Next()
    return out


def wire_points(wire):
    pts = []
    we = BRepTools_WireExplorer(wire)
    while we.More():
        edge = we.Current()
        ad = BRepAdaptor_Curve(edge)
        d = GCPnts_QuasiUniformDeflection(ad, DEFL)
        p = [(d.Value(i).X(), d.Value(i).Y()) for i in range(1, d.NbPoints() + 1)] if d.IsDone() else []
        if not p:
            a, b = ad.Value(ad.FirstParameter()), ad.Value(ad.LastParameter())
            p = [(a.X(), a.Y()), (b.X(), b.Y())]
        if edge.Orientation() == TopAbs_REVERSED:
            p.reverse()
        pts.extend(p[:-1])
        we.Next()
    return pts


def face_poly(face):
    outer = BRepTools.OuterWire_s(TopoDS.Face(face))
    o, holes = None, []
    e = TopExp_Explorer(face, TopAbs_WIRE)
    while e.More():
        w = TopoDS.Wire(e.Current())
        pts = wire_points(w)
        if len(pts) >= 3:
            if w.IsSame(outer):
                o = pts
            else:
                holes.append(pts)
        e.Next()
    if o is None:
        return None
    p = Polygon(o, holes)
    return p if p.is_valid else p.buffer(0)


def circle_count(face_list):
    b, comp = BRep_Builder(), TopoDS_Compound()
    b.MakeCompound(comp)
    for f in face_list:
        b.Add(comp, f)
    m = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(comp, TopAbs_EDGE, m)
    n = 0
    for i in range(1, m.Extent() + 1):
        try:
            if BRepAdaptor_Curve(TopoDS.Edge(m.FindKey(i))).GetType() == GeomAbs_Circle:
                n += 1
        except Exception:
            pass
    return n


def is_horizontal_plane(face, z=None):
    x0, y0, z0, x1, y1, z1 = bbox(face)
    if abs(z1 - z0) > 1e-6:
        return None
    if BRepAdaptor_Surface(TopoDS.Face(face)).GetType() != GeomAbs_Plane:
        return None
    return z0


def circular_ring(pts):
    if len(pts) < 12:
        return False
    cx = sum(p[0] for p in pts) / len(pts)
    cy = sum(p[1] for p in pts) / len(pts)
    rs = [math.hypot(p[0] - cx, p[1] - cy) for p in pts]
    r = sum(rs) / len(rs)
    return r > 1e-6 and (max(rs) - min(rs)) / r < 0.01


# ------------------------------------------------------------------ reference
def reference_face_validity(faces):
    """We check original contributing faces before repairing planar projections.

    Area is the sum of absolute OpenCascade surface areas, without unioning
    overlaps or measuring the repaired polygons. Invalid faces are diagnostic.
    """
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps
    count, area = 0, 0.0
    for face in faces:
        if not BRepCheck_Analyzer(face).IsValid():
            props = GProp_GProps()
            BRepGProp.SurfaceProperties_s(face, props)
            count += 1
            area += abs(props.Mass())
    return dict(invalid_faces=count, invalid_face_area=area)


def ref_layers(step_path, stem):
    ref = c.Step(step_path)
    comps = defaultdict(list)
    D, pcb = None, None
    for top in ref.free():
        for comp in ref.children(top):
            n = c.label_name(comp)
            if not n or n.startswith("=>"):
                n = c.label_name(ref.referred(comp))
            if n == stem + "_PCB":
                pcb = ref.shape(comp)
                D = bbox(pcb)[5]
            elif n.startswith(stem + "_"):
                comps[n[len(stem) + 1:]].append(ref.shape(comp))
    if D is None:
        D = 1.51
    groups = defaultdict(lambda: {"caps": [], "slabs": [], "vol": 0.0, "n": 0, "zmin": 1e9, "zmax": -1e9, "solid": True, "pad_extra": False, "invalid_solids": []})

    def add(key, sh, solid, cap_faces, vol=0.0):
        g = groups[key]
        g["caps"] += cap_faces
        if solid:
            bounds = bbox(sh)
            g["slabs"].extend((f, bounds[5] - bounds[2]) for f in cap_faces)
        g["vol"] += vol
        g["n"] += 1
        g["solid"] = solid
        if solid and not BRepCheck_Analyzer(sh).IsValid():
            g["invalid_solids"].append(list(bbox(sh)))
        b = bbox(sh)
        g["zmin"], g["zmax"] = min(g["zmin"], b[2]), max(g["zmax"], b[5])

    for kind in ("copper", "pad"):
        for sh in comps.get(kind, []):
            for so in c.solids(sh):
                x0, y0, z0, x1, y1, z1 = bbox(so)
                if z1 - z0 > 0.2:       # barrels (vias, through-hole pad barrels): not a layer
                    continue
                if z0 >= D - 1e-6:
                    key = ("copper", "top", 0)
                elif z1 <= 1e-6:
                    key = ("copper", "bottom", 0)
                else:
                    key = ("copper", "inner", round(z0, 3))
                caps = [f for f in faces_of(so) if (is_horizontal_plane(f) is not None and abs(is_horizontal_plane(f) - z1) < 1e-6)]
                add(key, so, True, caps, abs(c.volume(so).Mass()))
    for kind, lk in (("silkscreen", "silkscreen"), ("soldermask", "mask")):
        for sh in comps.get(kind, []):
            fl = faces_of(sh)
            if not fl:
                continue
            z = bbox(sh)[2]
            key = (lk, "top" if z > D / 2 else "bottom", 0)
            add(key, sh, False, [f for f in fl if is_horizontal_plane(f) is not None])
    out = {}
    for key, g in groups.items():
        face_validity = reference_face_validity(g["caps"])
        slabs = [(face_poly(f), t) for f, t in g["slabs"]]
        caps = [p for p, _ in slabs] if g["solid"] else map(face_poly, g["caps"])
        polys = [p for p in caps if p is not None and not p.is_empty]
        u = unary_union(polys) if polys else None
        out[key] = {"geom": u, "area": u.area if u is not None else 0.0,
                    "slabs": slabs, "sumarea": sum(p.area for p in polys), "vol": g["vol"] if g["solid"] else None,
                    "zmin": g["zmin"], "zmax": g["zmax"], "solid": g["solid"], "n": g["n"],
                    "invalid_solids": g["invalid_solids"],
                    **face_validity,
                    "circles": circle_count(g["caps"]), "kind": "solids" if g["solid"] else "flat faces"}
    if pcb is not None:
        outline = board_outline(pcb)
        if outline is not None:
            out[OUTLINE_KEY] = {"geom": outline}
    return out, D


# ------------------------------------------------------------------ module
def close_mask_partition_gaps(geometry):
    """We close coating-partition seams below 0.0001 mm, retaining real openings.

    Independently rounded complementary coats can leave nanometer-wide slits
    whose boundaries produce centimeter Hausdorff errors. This radius is 100
    times smaller than the comparison tolerance; we retain the raw filled area.
    """
    return geometry.buffer(.0001).buffer(-.0001)


def mod_layers(manifest, physical_copper_rims=False):
    groups = defaultdict(list)
    for o in manifest.get("overlays", []):
        k = o["kind"]
        if k == "copper" and "finish" in o:
            lk = "finish"
        elif k in ("copper", "mask", "silkscreen", "laminate"):
            lk = k
        else:
            lk = k
        side = o["side"]
        if lk == "copper" and side == "inner":
            key = (lk, side, o["name"])
        else:
            key = (lk, side, 0)
        groups[key].append(o)
    out = {}
    for key, ovs in groups.items():
        polys, vol, zs, rings, circ, arcs = [], 0.0, [], 0, 0, 0
        slabs = []
        for o in ovs:
            t = o.get("thickness") or 0.0
            ps = []
            for a in o["areas"]:
                # Count only explicit source-arc annotations, never fitted polygon circles.
                arcs += len(a.get("outer_arcs", []))
                arcs += sum(len(h) for h in a.get("holes_arcs", []))
                p = Polygon(a["outer"], a["holes"])
                p = p if p.is_valid else p.buffer(0)
                ps.append(p)
                for ring in [a["outer"]] + a["holes"]:
                    rings += 1
                    circ += circular_ring(ring)
            u = unary_union(ps) if ps else None
            if u is not None:
                vol += u.area * t
                slabs.append((u, t))
                polys.append(u)
            z = o["z"]
            zs += [z, z + t] if o["side"] != "bottom" else [z - t, z]
        u = unary_union(polys) if polys else None
        raw_area = u.area if u is not None else 0.0
        if key[0] == "mask" and len(ovs) > 1 and u is not None:
            u = close_mask_partition_gaps(u)
        raw_arcs = arcs
        if physical_copper_rims and key[0] == "copper" and key[1] in ("top", "bottom"):
            from rims import copper_rim_counts
            arcs, raw_arcs = copper_rim_counts(ovs)
        out[key] = {"mask_partition_normalized": key[0] == "mask" and len(ovs) > 1, "raw_partition_area": raw_area, "slabs": slabs, "raw_arcs": raw_arcs, "geom": u, "area": u.area if u is not None else 0.0, "vol": vol, "zmin": min(zs), "zmax": max(zs),
                    "arcs": arcs, "polyline_circles": circ, "thick": max((o.get("thickness") or 0.0) for o in ovs)}
    return out


# ------------------------------------------------------------------ compare
def dump_tree(step_path):
    """Names, nesting and bounding boxes of a reference STEP's assembly, to learn how an exporter labels layers."""
    ref = c.Step(step_path)
    lines = []

    from OCP.TopLoc import TopLoc_Location
    def walk(label, parent, depth):
        if depth > 64:
            raise ValueError('STEP assembly nesting exceeds 64')
        referred = ref.referred(label) if ref.st.IsReference_s(label) else label
        location = parent.Multiplied(ref.st.GetLocation_s(label))
        name = c.label_name(label)
        target = c.label_name(referred)
        n = name if label == referred else f'{name} -> {target}'
        shape = ref.shape(referred).Located(location)
        b = bbox(shape)
        box = " z %.4f..%.4f  xy %.3f,%.3f..%.3f,%.3f  faces %d" % (b[2], b[5], b[0], b[1], b[3], b[4], len(faces_of(shape)))
        lines.append("  " * depth + repr(n) + box)
        for child in ref.children(referred):
            walk(child, location, depth + 1)
    for top in ref.free():
        walk(top, TopLoc_Location(), 0)
    return "\n".join(lines)


def clip_copper_layer(layer, domain):
    """We intersect cap geometry and each thickness contribution independently.

    A drilled substrate cap is unsuitable as a clipping domain: its drill
    notches would remove the copper lining between the bore and drill radii.
    """
    clipped = dict(layer)
    geom = layer["geom"]
    clipped["geom"] = geom.intersection(domain) if geom is not None else None
    clipped["area"] = clipped["geom"].area if clipped["geom"] is not None else 0.0
    slabs = [(p.intersection(domain), t) for p, t in layer["slabs"] if p is not None]
    clipped["vol"] = sum(p.area * t for p, t in slabs)
    if "sumarea" in layer:
        clipped["sumarea"] = sum(p.area for p, _ in slabs)
    return clipped


OUTLINE_KEY = ("board", "outline", 0)


def board_outline(pcb):
    """We take the board's outer outline from the reference board solid's top cap.

    Only exterior rings count: drills and cutouts are holes in the cap, and
    clipping copper to them would remove plated hole linings.
    """
    from shapely.geometry import Polygon
    top = bbox(pcb)[5]
    rings = []
    for face in faces_of(pcb):
        z = is_horizontal_plane(face)
        if z is None or abs(z - top) > 1e-6:
            continue
        poly = face_poly(face)
        if poly is None or poly.is_empty:
            continue
        for part in getattr(poly, "geoms", [poly]):
            rings.append(Polygon(part.exterior))
    return unary_union(rings) if rings else None


def compare_layers(board, package, ref_path, classifier):
    from layers import band_layers
    with open(os.path.join(package, "manifest.json"), encoding="utf-8") as stream:
        manifest = json.load(stream)
    stem = os.path.splitext(os.path.basename(board))[0]
    res = {"board": stem, "rows": [], "notes": []}
    if classifier == "kicad":
        refl, D = ref_layers(ref_path, stem)
    else:
        refl, res["notes"] = band_reference(ref_path, band_layers(manifest))
        D = 0.0
    modl = mod_layers(manifest, physical_copper_rims=classifier == "kicad")
    res["ref_body_top"] = D
    domain = refl.pop(OUTLINE_KEY, {}).get("geom") if classifier == "kicad" else None

    # module groups by label; inner layers ordered top to bottom
    def labelled(d, inner_key_pos):
        out = {}
        inner = sorted([k for k in d if k[0] == "copper" and k[1] == "inner"], key=lambda k: -d[k]["zmax"])
        for i, k in enumerate(inner, 1):
            out[("copper", "inner %d" % i)] = d[k]
        for k, v in d.items():
            if not (k[0] == "copper" and k[1] == "inner"):
                out[(k[0], k[1])] = v
        return out
    inner_ref = sorted([k for k in refl if k[1] == "inner"], key=lambda k: -k[2])
    rl = {}
    for i, k in enumerate(inner_ref, 1):
        rl[("copper", "inner %d" % i)] = refl[k]
    for k, v in refl.items():
        if k[1] != "inner":
            rl[(k[0], k[1])] = v
    ml = labelled(modl, 0)
    for key in sorted(set(rl) | {k for k in ml if k[0] in ("copper", "mask", "silkscreen")},
                      key=lambda k: (["copper", "mask", "silkscreen"].index(k[0]) if k[0] in ("copper", "mask", "silkscreen") else 9, k[1])):
        a, b = rl.get(key), ml.get(key)
        if a is None and b is not None and b["area"] <= 0:
            continue
        if a is not None and a["area"] <= 0 and (b is None or b["area"] <= 0):
            continue
        row = {"layer": f"{key[0]} {key[1]}", "ref_kind": a["kind"] if a else "-", "ref_present": a is not None, "mod_present": b is not None}
        invalid = a.get("invalid_solids", []) if a else []
        row["ref_invalid_solids"] = invalid
        invalid_faces = a.get("invalid_faces", 0) if a else 0
        invalid_face_area = a.get("invalid_face_area", 0.0) if a else 0.0
        row.update(ref_invalid_faces=invalid_faces, ref_invalid_face_area=invalid_face_area)
        causes = []
        if invalid:
            causes.append(f"reference contains {len(invalid)} invalid solids; repaired planar areas are diagnostic only")
        if invalid_faces:
            causes.append(f"KiCad reference has {invalid_faces} invalid face(s) covering {invalid_face_area:.2f} mm2")
        if a is None or b is None:
            row.update(result="FAIL", cause="; ".join(causes + ["layer missing in module" if a else "layer extra in module (reference has none)"]),
                       ref_area=a["area"] if a else None, mod_area=b["area"] if b else None,
                       hausdorff_mm=None, edge_p99_mm=None, area_diff_pct=None)
            res["rows"].append(row)
            continue
        normalization = ""
        if key[0] == "mask" and b.get("mask_partition_normalized"):
            row['raw_mod_area'] = b['raw_partition_area']
            normalization = "mask coat partition seams closed within 0.0001 mm (raw area %.9f mm2)" % b['raw_partition_area']
        if domain is not None and key[0] == "copper":
            ca, cb = clip_copper_layer(a, domain), clip_copper_layer(b, domain)
            if abs(ca["area"] - a["area"]) > 1e-6 or abs(cb["area"] - b["area"]) > 1e-6:
                row.update(raw_ref_area=a["area"], raw_mod_area=b["area"],
                           raw_ref_vol=a["vol"], raw_mod_vol=b["vol"])
                normalization = ("copper past the board edge: both sides clipped to the board outline "
                                 "(reference %.6f -> %.6f mm2, ours %.6f -> %.6f mm2); rim counts are unclipped"
                                 % (a["area"], ca["area"], b["area"], cb["area"]))
                row["normalization_note"] = normalization
            a, b = ca, cb
        ga, gb = a["geom"], b["geom"]
        sd = ga.symmetric_difference(gb).area if (ga is not None and gb is not None) else a["area"] + b["area"]
        sd_pct = 100 * sd / a["area"] if a["area"] else 0.0
        area_diff_pct = 100 * abs(b["area"] - a["area"]) / a["area"] if a["area"] else 0.0
        haus, p99 = edge_distances(ga, gb)
        area_ok = haus is not None and haus <= TOL_EDGE and area_diff_pct <= TOL_AREA
        zref, zmod = (a["zmin"], a["zmax"]), (b["zmin"], b["zmax"])
        if a["solid"]:
            z_ok = abs(zref[0] - zmod[0]) < TOL_Z and abs(zref[1] - zmod[1]) < TOL_Z
        else:
            z_ok = zmod[0] - TOL_Z <= zref[0] <= zmod[1] + TOL_Z
        vol_diff = None
        vol_ok = True
        if a["solid"] and a["vol"]:
            vol_diff = 100 * (b["vol"] - a["vol"]) / a["vol"]
            vol_ok = abs(vol_diff) < TOL_VOL
        rim_ok = a["circles"] == b["arcs"]
        overlap = 100 * (a["sumarea"] / a["area"] - 1) if a["area"] else 0.0
        if normalization:
            causes.append(normalization)
        if not area_ok:
            causes.append("outline differs (area %.3f %%; Hausdorff %s mm)" % (area_diff_pct, haus))
        if not z_ok:
            causes.append("z range differs")
        if a["solid"] and not vol_ok:
            ratio = b["vol"] / a["vol"] if a["vol"] else 0
            if area_ok and a["solid"] and overlap > 0.5 and abs(ratio - 1) < 0.5:
                causes.append("volume: KiCad solids overlap (not fused), double count %.1f %%" % overlap)
            else:
                causes.append("thickness/volume differs (ref %.4f vs module %.4f mm3)" % (a["vol"], b["vol"]))
        row.update(ref_area=a["area"], mod_area=b["area"], symdiff_pct=sd_pct, area_diff_pct=area_diff_pct, hausdorff_mm=haus, hausdorff_worst=getattr(edge_distances, "worst", None), edge_p99_mm=p99, ref_z=zref, mod_z=zmod,
                   ref_vol=a["vol"], mod_vol=b["vol"] if a["solid"] else None, vol_diff_pct=vol_diff,
                   ref_circles=a["circles"], mod_arcs=b["arcs"], mod_raw_arcs=b["raw_arcs"], mod_polyline_circles=b["polyline_circles"],
                   area_ok=area_ok, z_ok=z_ok, vol_ok=vol_ok, rim_ok=rim_ok, ref_overlap_pct=overlap, ref_solids=a["n"],
                   ref_thick=a["zmax"] - a["zmin"], mod_thick=b["thick"],
                   result="FAIL" if invalid else ("PASS" if area_ok else "FAIL"), cause="; ".join(causes))
        res["rows"].append(row)
    res["module_overlay_kinds"] = sorted({f"{k[0]} {k[1]}" for k in modl})
    return res



def band_reference(path, bands):
    """Classify individual solids (or standalone planar faces), never names."""
    from layers import classify_band
    ref = c.Step(path)
    groups, notes = defaultdict(list), []
    for root in ref.free():
        shape = ref.shape(root)
        solids = c.solids(shape)
        loose = TopExp_Explorer(shape, TopAbs_FACE, TopAbs_SOLID)
        items = [(solid, True) for solid in solids]
        while loose.More():
            items.append((loose.Current(), False))
            loose.Next()
        for index, (item, solid) in enumerate(items, 1):
            bounds = bbox(item)
            try:
                key = classify_band(bounds[2], bounds[5], bands)
            except ValueError as error:
                notes.append(str(error))
                continue
            if key is None:
                notes.append(f"Unclassified reference shape {index}: Z {bounds[2]:.6f}..{bounds[5]:.6f} mm; inspect --dump-tree")
                continue
            if key[1] == "inner":
                key = (key[0], key[1], round(bounds[2], 6))
            groups[key].append((item, solid, bounds))
    out = {}
    for key, items in groups.items():
        caps, volumes = [], []
        for item, solid, bounds in items:
            caps.extend(f for f in faces_of(item) if is_horizontal_plane(f) is not None
                        and abs(is_horizontal_plane(f) - bounds[5]) < 1e-6)
            if solid:
                volumes.append(abs(c.volume(item).Mass()))
        polys = [p for p in map(face_poly, caps) if p is not None and not p.is_empty]
        union = unary_union(polys) if polys else None
        out[key] = dict(geom=union, area=union.area if union is not None else 0.0,
                        sumarea=sum(p.area for p in polys), vol=sum(volumes) if volumes else None,
                        zmin=min(b[2] for _, _, b in items), zmax=max(b[5] for _, _, b in items),
                        solid=bool(volumes), n=len(items), circles=circle_count(caps), kind="Z-band geometry")
    return out, notes


# ------------------------------------------------------------------ bodies/packages

def package_bodies(package):
    from pathlib import Path
    from OCP.gp import gp_Trsf
    from OCP.BRepBuilderAPI import BRepBuilderAPI_Transform
    from bodies import IDENTITY, pose_delta
    root = Path(package).resolve()
    manifest = json.loads((root / 'manifest.json').read_text(encoding='utf-8'))
    models = {model['id']: model['file'] for model in manifest['models']}
    result, cache = [], {}
    for part in manifest['parts']:
        if part['name'] == 'Plating':
            continue  # Copper barrels are overlays, not substrate or component bodies.
        path = (root / models[part['model']]).resolve()
        if not path.is_relative_to(root):
            raise ValueError('model path escapes package')
        if path not in cache:
            step = c.Step(str(path))
            shapes = [step.shape(label) for label in step.free()]
            builder, shape = BRep_Builder(), TopoDS_Compound()
            builder.MakeCompound(shape)
            for item in shapes:
                builder.Add(shape, item)
            cache[path] = shape
        pose = part.get('transform', [IDENTITY[0:4], IDENTITY[4:8], IDENTITY[8:12]])
        pose = [value for row in pose for value in row]
        pose_delta(pose, IDENTITY)
        transform = gp_Trsf()
        transform.SetValues(*pose)
        shape = BRepBuilderAPI_Transform(cache[path], transform, True).Shape()
        result.append(dict(name=part['name'], shape=shape, bbox=bbox(shape), pose=pose))
    return manifest, result


def reference_bodies(path, *, solids_only=False):
    """We retain names from designator assemblies and accumulate instance locations."""
    from OCP.TopLoc import TopLoc_Location
    from bodies import product_name
    ref = c.Step(path)
    result, counts = [], defaultdict(int)

    def walk(label, parent, depth, inherited=''):
        if depth > 64:
            raise ValueError('STEP assembly nesting exceeds 64')
        referred = ref.referred(label) if ref.st.IsReference_s(label) else label
        location = parent.Multiplied(ref.st.GetLocation_s(label))
        name = product_name(c.label_name(label), c.label_name(referred), inherited)
        children = ref.children(referred)
        if children:
            for child in children:
                walk(child, location, depth + 1, name)
            return
        shape = ref.shape(referred).Located(location)
        if not c.solids(shape):
            if solids_only:
                return
            raise ValueError('non-solid reference body: ' + c.label_name(label))
        counts[name] += 1
        if name and counts[name] > 1:
            name = f'{name} body {counts[name]}'
        trsf = location.Transformation()
        pose = [trsf.Value(i, j) for i in range(1, 4) for j in range(1, 5)]
        result.append(dict(name=name, shape=shape, bbox=bbox(shape), pose=pose))
    for label in ref.free():
        walk(label, TopLoc_Location(), 0)
    return result


def select_board(items, expected):
    candidates = [i for i, body in enumerate(items)
                  if body['name'].lower() in ('board', 'pcb', 'board body')
                  or body['name'].lower().endswith('_pcb')]
    if not candidates:
        # Substrate fallback: nearest six bounding-box coordinates, never largest solid.
        distances = sorted((max(abs(x-y) for x, y in zip(body['bbox'], expected['bbox'])), i)
                           for i, body in enumerate(items))
        if not distances or (len(distances) > 1 and abs(distances[0][0]-distances[1][0]) < 1e-9):
            raise ValueError('missing/ambiguous reference board; inspect --dump-tree')
        candidates = [distances[0][1]]
    if len(candidates) != 1:
        raise ValueError('multiple reference board bodies')
    index = candidates[0]
    return items[index], [body for i, body in enumerate(items) if i != index]


def board_caps(body):
    bounds = body['bbox']
    caps = []
    for z in (bounds[2], bounds[5]):
        polygons = [face_poly(f) for f in faces_of(body['shape'])
                    if is_horizontal_plane(f) is not None and abs(is_horizontal_plane(f)-z) < 1e-6]
        polygons = [p for p in polygons if p is not None and not p.is_empty]
        if not polygons:
            raise ValueError('board has no horizontal cap at Z ' + str(z))
        caps.append(unary_union(polygons))
    return caps


def omit_absent_vias(reference, package, vias):
    """We fill only isolated, circular drill rings identified by the board reader.

    A reference opening intersecting the drill keeps it in the comparison, even
    if its size is wrong. Pad holes and cutouts never qualify by size alone.
    """
    omitted, fills = [], []
    reference_holes = [Polygon(r) for p in shapely.get_parts(reference) for r in p.interiors]
    for poly in shapely.get_parts(package):
        for ring in poly.interiors:
            hole = Polygon(ring)
            x0, y0, x1, y1 = hole.bounds
            for via in vias:
                x, y, diameter = via
                if (hole.centroid.distance(shapely.Point(x, y)) <= .001
                        and max(abs(x1-x0-diameter), abs(y1-y0-diameter)) <= .001
                        and circular_ring(list(ring.coords)[:-1])
                        and not any(h.intersects(hole) for h in reference_holes)):
                    fills.append(hole)
                    omitted.append(via)
                    break
    return unary_union([package] + fills), omitted


def omit_absent_square_pads(reference, package, pads):
    """We fill only reader-identified square drills absent from the reference.

    We verify the full rotated boundary within 0.001 mm, not just its bounds.
    As with vias, any intersecting reference opening keeps the drill measured.
    """
    from shapely.affinity import rotate, translate
    omitted, fills = [], []
    reference_holes = [Polygon(r) for p in shapely.get_parts(reference) for r in p.interiors]
    for poly in shapely.get_parts(package):
        for ring in poly.interiors:
            hole = Polygon(ring)
            for pad in pads:
                x, y, side, rotation = pad
                if side <= 0:
                    continue
                half = side / 2
                square = Polygon([(-half, -half), (half, -half), (half, half), (-half, half)])
                square = translate(rotate(square, rotation, origin=(0, 0)), x, y)
                if (hole.centroid.distance(shapely.Point(x, y)) <= .001
                        and hole.boundary.hausdorff_distance(square.boundary) <= .001
                        and not any(h.intersects(hole) for h in reference_holes)):
                    fills.append(hole)
                    omitted.append(pad)
                    break
    return unary_union([package] + fills), omitted


def equivalent_placed_solids(a, b):
    """We verify reframed bodies by two Boolean differences, never a fitted pose.

    We allow only 0.01% residual volume (at least 1e-6 mm^3) for export
    rounding, and still require the original 0.01 mm bounding-box check.
    """
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
    volumes = [abs(c.volume(item['shape']).Mass()) for item in (a, b)]
    if min(volumes) <= 0:
        return False
    limit = max(1e-6, min(volumes) * .0001)
    for left, right in ((a, b), (b, a)):
        cut = BRepAlgoAPI_Cut(left['shape'], right['shape'])
        if not cut.IsDone() or abs(c.volume(cut.Shape()).Mass()) > limit:
            return False
    return True


def board_rows(a, b, vias=(), notes=None, square_pad_drills=()):
    from bodies import match_items
    rows = []
    def add(label, distance, av=None, bv=None):
        rows.append(dict(item='Board', measurement=label, distance_mm=distance,
                         ref_value=av, mod_value=bv,
                         result='PASS' if distance is not None and distance <= .01 else 'FAIL'))
    ta, tb = a['bbox'][5]-a['bbox'][2], b['bbox'][5]-b['bbox'][2]
    add('thickness', abs(ta-tb), ta, tb)
    for side, ga, gb in zip(('bottom', 'top'), board_caps(a), board_caps(b)):
        zindex = 2 if side == 'bottom' else 5
        add(side + ' face Z', abs(a['bbox'][zindex]-b['bbox'][zindex]), a['bbox'][zindex], b['bbox'][zindex])
        gb, omitted = omit_absent_vias(ga, gb, vias)
        if omitted and notes is not None:
            notes.append(f"{side}: via holes not in Altium's export: {len(omitted)}; "
                         + json.dumps(omitted))
        gb, omitted = omit_absent_square_pads(ga, gb, square_pad_drills)
        if omitted and notes is not None:
            notes.append(f"{side}: square pad holes not in Altium's export: {len(omitted)}; "
                         + json.dumps(omitted))
        distance, _ = edge_distances(ga, gb)
        add(side + ' boundaries (outline, cutouts, drills)', distance, ga.area, gb.area)
        def holes(geom):
            result = []
            for poly in shapely.get_parts(geom):
                for ring in poly.interiors:
                    hole = Polygon(ring)
                    x0, y0, x1, y1 = hole.bounds
                    result.append(dict(name='', bbox=(x0, y0, 0, x1, y1, 0), geom=hole))
            return result
        ha, hb = holes(ga), holes(gb)
        rows.append(dict(item='Board', measurement=side + ' opening count', ref_value=len(ha), mod_value=len(hb),
                         result='PASS' if len(ha) == len(hb) else 'FAIL'))
        for i, (ah, bh, _) in enumerate(match_items(ha, hb), 1):
            if ah is None or bh is None:
                add(f'{side} opening {i}', None, 'present' if ah else 'missing', 'present' if bh else 'missing')
                rows[-1].update(ref_bbox=ah['bbox'] if ah else None,
                                mod_bbox=bh['bbox'] if bh else None)
                continue
            ac, bc = ah['geom'].centroid, bh['geom'].centroid
            size_a = [ah['bbox'][j+3]-ah['bbox'][j] for j in (0, 1)]
            size_b = [bh['bbox'][j+3]-bh['bbox'][j] for j in (0, 1)]
            add(f'{side} opening {i} center', ac.distance(bc), [ac.x, ac.y], [bc.x, bc.y])
            add(f'{side} opening {i} XY size', max(abs(x-y) for x, y in zip(size_a, size_b)), size_a, size_b)
    return rows


def compare_body_items(board, package, reference, vias=(), altium_frames=False, square_pad_drills=()):
    from bodies import match_items, component_row
    boards = [item for item in package if item['name'] == 'Board']
    if len(boards) != 1:
        raise ValueError('package must have exactly one Board part')
    pb = boards[0]
    rb, rc = select_board(reference, pb)
    notes = []
    rows = board_rows(rb, pb, vias, notes, square_pad_drills)
    pc = [item for item in package if item['name'] != 'Board']
    for a, b, method in match_items(rc, pc):
        row = component_row(a, b, method)
        if (altium_frames and a is not None and b is not None
                and row['result'] == 'FAIL' and row['bbox_mm'] <= .01):
            row['placed_solid_equivalent'] = equivalent_placed_solids(a, b)
            if row['placed_solid_equivalent']:
                row.update(result='PASS', cause='equivalent placed solid; different local model frame')
        rows.append(row)
    return dict(board=os.path.splitext(os.path.basename(board))[0], rows=[], body_rows=rows, notes=notes)


def compare_bodies(board, package, reference, altium_top_origin=False, via_drills=(), square_pad_drills=()):
    _, items = package_bodies(package)
    refs = reference_bodies(reference)
    if altium_top_origin:
        from OCP.gp import gp_Trsf, gp_Vec
        from OCP.TopLoc import TopLoc_Location
        boards = [item for item in items if item['name'] == 'Board']
        if len(boards) != 1:
            raise ValueError('package must have exactly one Board part')
        package_board = boards[0]
        reference_board, _ = select_board(refs, package_board)
        if abs(reference_board['bbox'][5]) > 0.00001:
            raise ValueError('Altium top-origin requires reference Board top at Z=0')
        top = package_board['bbox'][5]
        transform = gp_Trsf()
        transform.SetTranslation(gp_Vec(0, 0, top))
        for item in refs:
            item['shape'] = item['shape'].Moved(TopLoc_Location(transform))
            item['bbox'] = bbox(item['shape'])
            item['pose'][11] += top
    result = compare_body_items(board, items, refs, via_drills, altium_top_origin, square_pad_drills)
    result['reference_z_shift_mm'] = top if altium_top_origin else 0
    return result


def compare_packages(board, package, reference):
    manifest, items = package_bodies(package)
    ref_manifest, ref_items = package_bodies(reference)
    result = compare_body_items(board, items, ref_items)
    ml, rl = mod_layers(manifest), mod_layers(ref_manifest)
    substrate = next(item for item in ref_items if item["name"] == "Board")
    domain = board_outline(substrate["shape"])
    for key in sorted(set(ml) | set(rl)):
        a, b = rl.get(key), ml.get(key)
        row = dict(layer=' '.join(str(k) for k in key), result='FAIL')
        if a is None or b is None:
            row['cause'] = 'missing package overlay' if b is None else 'extra package overlay'
        else:
            if domain is not None and key[0] in ('copper', 'finish'):
                row.update(raw_ref_area=a['area'], raw_mod_area=b['area'])
                a, b = clip_copper_layer(a, domain), clip_copper_layer(b, domain)
                row['normalization_note'] = 'both packages clipped to the board outline'
            haus, _ = edge_distances(a['geom'], b['geom'])
            pct = 100*abs(a['area']-b['area'])/a['area'] if a['area'] else (0 if not b['area'] else None)
            ok = haus is not None and haus <= .01 and pct is not None and pct <= .5
            row.update(ref_area=a['area'], mod_area=b['area'], hausdorff_mm=haus, area_diff_pct=pct,
                       result='PASS' if ok else 'FAIL', cause='' if ok else 'overlay boundary or net area differs')
        if key[0] == 'mask' and a is not None and b is not None and (a.get('mask_partition_normalized') or b.get('mask_partition_normalized')):
            row['raw_ref_area'] = a.get('raw_partition_area', a['area'])
            row['raw_mod_area'] = b.get('raw_partition_area', b['area'])
            row['cause'] += '; mask coat partition seams closed within 0.0001 mm'
        result['rows'].append(row)
    return result
