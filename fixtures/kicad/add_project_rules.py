# Builds the test board k10-project-rules and its project file with KiCad's own scripting, and
# prints the class KiCad gives each net. Released under CC0 1.0, as the board's README.txt says.
# Run inside the KiCad 10 image: python3 add_project_rules.py OUTPUT_FOLDER
import sys

import pcbnew

NAME = "k10-project-rules"
MM = pcbnew.FromMM

# net, center line y, width
TRACKS = [("USB_P", 10.0, 0.12), ("USB_N", 10.27, 0.12), ("+3V3", 15.0, 0.5),
          ("SIG", 15.66, 0.12), ("MIX", 20.0, 0.12)]

# name, priority, clearance, track, via, drill, pair width, pair gap
DEFAULT = ("Default", None, 0.15, 0.13, 0.45, 0.2, 0.14, 0.16)
CLASSES = [("Fast", 0, 0.1, 0.12, 0.5, 0.25, 0.12, 0.17),
           ("Power", 1, 0.3, 0.5, 0.8, 0.4, 0.18, 0.19)]


def fill(netclass, values):
    _, priority, clearance, track, via, drill, pair_width, pair_gap = values
    if priority is not None:
        netclass.SetPriority(priority)
    netclass.SetClearance(MM(clearance))
    netclass.SetTrackWidth(MM(track))
    netclass.SetViaDiameter(MM(via))
    netclass.SetViaDrill(MM(drill))
    netclass.SetDiffPairWidth(MM(pair_width))
    netclass.SetDiffPairGap(MM(pair_gap))


def main(folder):
    path = f"{folder}/{NAME}.kicad_pcb"
    board = pcbnew.NewBoard(path)
    corners = [(0, 0), (40, 0), (40, 30), (0, 30)]
    for start, end in zip(corners, corners[1:] + corners[:1]):
        edge = pcbnew.PCB_SHAPE(board, pcbnew.SHAPE_T_SEGMENT)
        edge.SetStart(pcbnew.VECTOR2I(MM(start[0]), MM(start[1])))
        edge.SetEnd(pcbnew.VECTOR2I(MM(end[0]), MM(end[1])))
        edge.SetLayer(pcbnew.Edge_Cuts)
        edge.SetWidth(MM(0.05))
        board.Add(edge)
    for name, y, width in TRACKS:
        net = pcbnew.NETINFO_ITEM(board, name)
        board.Add(net)
        track = pcbnew.PCB_TRACK(board)
        track.SetStart(pcbnew.VECTOR2I(MM(10), MM(y)))
        track.SetEnd(pcbnew.VECTOR2I(MM(20), MM(y)))
        track.SetWidth(MM(width))
        track.SetLayer(pcbnew.F_Cu)
        track.SetNet(net)
        board.Add(track)

    settings = board.GetDesignSettings()
    settings.m_MinClearance = MM(0.09)
    settings.m_TrackMinWidth = MM(0.1)
    settings.m_ViasMinSize = MM(0.4)
    settings.m_MinThroughDrill = MM(0.2)
    settings.m_ViasMinAnnularWidth = MM(0.05)
    settings.m_HoleToHoleMin = MM(0.21)
    settings.m_HoleClearance = MM(0.22)
    settings.m_CopperEdgeClearance = MM(0.23)

    nets = settings.m_NetSettings
    fill(nets.GetDefaultNetclass(), DEFAULT)
    for values in CLASSES:
        netclass = pcbnew.NETCLASS(values[0])
        fill(netclass, values)
        nets.SetNetclass(values[0], netclass)
    nets.SetNetclassPatternAssignment("USB_?", "Fast")
    nets.SetNetclassPatternAssignment("+3V*", "Power")
    nets.SetNetclassPatternAssignment("MIX", "Power")
    nets.SetNetclassPatternAssignment("M.X", "Fast")
    pcbnew.SaveBoard(path, board)

    again = pcbnew.LoadBoard(path)
    nets = again.GetDesignSettings().m_NetSettings
    for name, _, _ in TRACKS:
        netclass = nets.GetEffectiveNetClass(name)
        print(name, "|", netclass.GetHumanReadableName(), "|",
              pcbnew.ToMM(netclass.GetClearance()), pcbnew.ToMM(netclass.GetTrackWidth()))


main(sys.argv[1])
