"""Original CC0 controlled copper boards; no KiCad installation needed to write them."""
import argparse
from pathlib import Path

CC0 = 'Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/'
HEAD = '''(kicad_pcb (version 20241229) (generator "dutchman-test")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))
(setup (pad_to_mask_clearance 0))
(net 1 "probe")
(gr_rect (start 100 100) (end 120 120) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
'''


def cases():
    """Each series changes one number or one feature; all centers stay fixed."""
    for shape in ('circle', 'oval', 'roundrect', 'rect'):
        for size in (0.5, 1.0, 2.7, 4.3):
            for drill in (0, 0.3):
                yield dict(name=f'{shape}-{size:g}-d{drill:g}', shape=shape,
                           x=size, y=size if shape == 'circle' else size * 1.5,
                           drill=drill, zone=False, ring=0)
    for width in (0.2, 0.3, 0.4):
        for drill in (0, 0.3):
            yield dict(name=f'ring-w{width:g}-d{drill:g}', shape='custom',
                       x=0.5, y=0.5, drill=drill, zone=False, ring=width)
    # A connected pad is absorbed by the zone. A foreign-net pad cuts a clearance
    # hole, whose boundary can reveal chord/drill ordering independently of a rim.
    for zone in ('solid', 'clearance'):
        for drill in (0, 0.3):
            yield dict(name=f'zone-{zone}-d{drill:g}', shape='circle', x=2.7,
                       y=2.7, drill=drill, zone=zone, ring=0)


    # A drill crossing the outer contour distinguishes cutting before/after
    # chord simplification; a centered drill alone cannot establish that order.
    for shape, offset in (('circle', 1.3), ('custom', 1.2)):
        yield dict(name=f'{shape}-offset-drill', shape=shape, x=2.7 if shape == 'circle' else 0.5,
                   y=2.7 if shape == 'circle' else 0.5, drill=0.3,
                   drill_offset=offset, zone=False, ring=0.3 if shape == 'custom' else 0)
    for height in (0.001, 0.0029, 0.0031, 0.005):
        for graphic in (False, True):
            yield dict(name=f"chord-{height:g}-{'graphic' if graphic else 'pad'}",
                       shape='custom', x=0.1, y=0.1, drill=0, zone=False,
                       ring=0, bump=height, graphic=graphic)


def render(c):
    drilled = c['drill'] != 0
    pad_type = 'thru_hole' if drilled else 'smd'
    layers = '"*.Cu" "*.Mask"' if drilled else '"F.Cu" "F.Mask"'
    offset = f'(offset {c["drill_offset"]} 0)' if c.get('drill_offset') else ''
    drill = f'(drill {c["drill"]} {offset})' if drilled else ''
    extra = '(roundrect_rratio 0.25)' if c['shape'] == 'roundrect' else ''
    if c['ring']:
        extra = f'''(options (clearance outline) (anchor circle))
(primitives (gr_circle (center 0 0) (end 1.2 0) (width {c['ring']}) (fill no)))'''
    if 'bump' in c:
        # The extra midpoint lies just outside a 4 by 2 mm rectangle.
        pts = f'(pts (xy -2 -1) (xy 0 {-1-c["bump"]:g}) (xy 2 -1) (xy 2 1) (xy -2 1))'
        if c['graphic']:
            # Footprint coordinates keep the pad and graphic input vertices identical.
            return HEAD + f'''(footprint "test:Probe" (layer "F.Cu") (at 110 110)
(fp_poly {pts} (stroke (width 0) (type default)) (fill solid) (layer "F.Cu")))
)\n'''
        extra = f'(options (clearance outline) (anchor circle)) (primitives (gr_poly {pts} (width 0) (fill yes)))'
    net = 0 if c['zone'] == 'clearance' else 1
    pad = f'''(footprint "test:Probe" (layer "F.Cu") (at 110 110)
(pad "1" {pad_type} {c['shape']} (at 0 0) (size {c['x']:g} {c['y']:g})
{drill} (layers {layers}) (net {net} "{'probe' if net else ''}") {extra}))
'''
    zone = ''
    if c['zone']:
        zone = '''(zone (net 1) (net_name "probe") (layer "F.Cu") (hatch edge 0.5)
(connect_pads yes (clearance 0.2)) (min_thickness 0.1)
(fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3))
(polygon (pts (xy 106 106) (xy 114 106) (xy 114 114) (xy 106 114))))
'''
    return HEAD + pad + zone + ')\n'


def write(out, all_cases=False):
    out.mkdir(parents=True, exist_ok=True)
    from copper_rule_evidence import retained
    for c in cases():
        if not all_cases and not retained(c['name']):
            continue
        name = 'copper-rule-' + c['name']
        (out / (name + '.kicad_pcb')).write_text(render(c))
        desc = (f"Pad at (110,110), rotation 0 degrees, shape {c['shape']}, "
                f"size {c['x']:g} by {c['y']:g} mm; "
                f"{'plated round drill ' + str(c['drill']) + ' mm' if c['drill'] else 'no drill'}.\n")
        if c['shape'] == 'roundrect':
            desc += 'Roundrect corner radius is 0.25 times the shorter pad dimension.\n'
        if c.get('drill_offset'):
            desc += f"Drill offset ({c['drill_offset']},0) mm relative to the pad center, crossing the outer contour.\n"
        if 'bump' in c:
            desc = (f"{'Filled footprint graphic' if c['graphic'] else 'Custom pad with 0.1 mm circle anchor'} at (110,110).\n"
                    f"Local polygon vertices (-2,-1), (0,{-1-c['bump']:g}), (2,-1), (2,1), (-2,1) mm; width 0.\n"
                    f"Middle vertex protrudes {c['bump']} mm; no drill.\n")
        if c['ring']:
            desc += f"Circle anchor diameter 0.5 mm; ring primitive radius 1.2 mm, width {c['ring']} mm.\n"
        if c['zone']:
            desc += (f"F.Cu zone from (106,106) to (114,114), net probe, solid connection, clearance 0.2 mm,\n"
                     f"minimum thickness 0.1 mm, thermal gap/bridge 0.3 mm; pad net {'unconnected' if c['zone'] == 'clearance' else 'probe'}.\n"
                     'Fill with KiCad 10.0.8 before measuring; no cached fill is supplied.\n')
        (out / (name + '.README.txt')).write_text(
            CC0 + '\n\nWe wrote this synthetic board with fixtures/kicad/copper_rule_probe.py.\n'
            '20 by 20 mm outline from (100,100) to (120,120), thickness 1.6 mm.\n'
            'Coordinates are millimeters, page Y down. Mask clearance 0 mm.\n' + desc +
            'Written for measurement with KiCad 10.0.8; not yet saved or exported by KiCad.\n')


if __name__ == '__main__':
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--out', type=Path, default=Path('crates/kicad-pcb/tests/boards'))
    ap.add_argument('--all', action='store_true', help='Generate all 52 measurement cases outside the retained subset')
    args = ap.parse_args()
    write(args.out, all_cases=args.all)
