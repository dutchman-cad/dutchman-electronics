"""Two differential pairs and the net classes with their pair width and gap, saved with the project
file by KiCad 10's Python:   python3 build_k10_diff_pair.py NAME.kicad_pcb
"""
import sys

import pcbnew

MM = pcbnew.FromMM
PATH = sys.argv[1]
SHIFT = 0.144975  # 0.35 * tan(22.5 degrees): where the outer track of a bend turns

TRACKS = [("USB_P", 0.2, pcbnew.F_Cu, [(5, 10), (20, 10), (25, 15), (33, 15)]),
          ("USB_N", 0.2, pcbnew.F_Cu, [(5, 10.35), (20 - SHIFT, 10.35), (25 - SHIFT, 15.35), (33, 15.35)]),
          ("CLK+", 0.12, pcbnew.B_Cu, [(36, 5), (36, 25)]),
          ("CLK-", 0.12, pcbnew.B_Cu, [(36.3, 5), (36.3, 25)])]
# name, clearance, track width, pair width, pair gap
CLASSES = [("Default", 0.12, 0.2, 0.25, 0.22), ("Usb", 0.13, 0.21, 0.2, 0.15), ("Clock", 0.14, 0.22, 0.12, 0.18)]


def v(x, y):
    return pcbnew.VECTOR2I(MM(100 + x), MM(100 + y))


board = pcbnew.NewBoard(PATH)
edge = pcbnew.PCB_SHAPE(board, pcbnew.SHAPE_T_RECT)
edge.SetStart(v(0, 0))
edge.SetEnd(v(40, 30))
edge.SetLayer(pcbnew.Edge_Cuts)
edge.SetWidth(MM(0.1))
board.Add(edge)
for name, width, layer, points in TRACKS:
    net = pcbnew.NETINFO_ITEM(board, name)
    board.Add(net)
    for a, b in zip(points, points[1:]):
        track = pcbnew.PCB_TRACK(board)
        track.SetStart(v(*a))
        track.SetEnd(v(*b))
        track.SetWidth(MM(width))
        track.SetLayer(layer)
        track.SetNet(net)
        board.Add(track)
board.GetDesignSettings().m_TrackMinWidth = MM(0.1)
nets = board.GetDesignSettings().m_NetSettings
for i, (name, clearance, track, width, gap) in enumerate(CLASSES):
    rule = nets.GetDefaultNetclass() if i == 0 else pcbnew.NETCLASS(name)
    rule.SetClearance(MM(clearance))
    rule.SetTrackWidth(MM(track))
    rule.SetDiffPairWidth(MM(width))
    rule.SetDiffPairGap(MM(gap))
    if i:
        rule.SetPriority(i - 1)
        nets.SetNetclass(name, rule)
nets.SetNetclassPatternAssignment("USB_?", "Usb")
nets.SetNetclassPatternAssignment("CLK*", "Clock")
pcbnew.SaveBoard(PATH, board)
again = pcbnew.LoadBoard(PATH).GetDesignSettings().m_NetSettings
for name, *_ in TRACKS:
    rule = again.GetEffectiveNetClass(name)
    print(name, rule.GetHumanReadableName(), pcbnew.ToMM(rule.GetDiffPairWidth()), pcbnew.ToMM(rule.GetDiffPairGap()))
