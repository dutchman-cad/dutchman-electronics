Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

IPC-2581 exports of our own CC0 test boards. Each board is written more than once, and the files of
one board differ only by the revision (B or C) or by the unit (mm or in), so they must read as one
board. The numbers of each board are in the README.txt beside its source.

Sources, in crates/kicad-pcb/tests/boards (k10-drawings has its own README here, with its C.mm export):
  k10-oval-drills.kicad_pcb: slots, plain and turned
    SHA-256 83374e97c6ee5ce25eaf63b2f61a98df5bc017ad95cee42e540911e3cd9be5c0
  k10-model-placements.kicad_pcb: parts on both sides
    SHA-256 3cb53241366d16d2e09976642ab24739478d502a14e72c6afbde407406506e4c
  k10-four-layer-stackup.kicad_pcb: a stack of four copper layers
    SHA-256 33fcc0f0732f47e255b0aac332e33f2c573453d8d42aa36748f584cadff71466
  k10-one-zone.kicad_pcb: a saved fill
    SHA-256 fc2bf2d62d41742c6aa25534b2adc9e0a5bedce1f1f653d52b645e48788db51c
  k10-via-fill.kicad_pcb: filled, plugged, and capped vias
    SHA-256 5c8f68697bd72447021be0eb79b5de7d589771cacab0a1ffa798c19dd24b118e
  k10-outline-shapes.kicad_pcb: a rounded corner, a round and two straight cutouts
    SHA-256 f3762aef96cbf20c065131a762a328674dce91d87aed7221533a0388eeac77d5
  line-styles.kicad_pcb (in crates/kicad-pcb/tests/boards): dashed, dotted, and dash-dot lines on silkscreen
    SHA-256 bc89e26ff33d9cb5e3adee7dae3c50826b94744c2cd2d92ea1816ef8b362bfab

Outputs, with SHA-256 and size in bytes:
  0d4e559a7affc011c66c67cad5efeeb93f0821ee87321f8d1ceae934f69e5fc2   33633  k10-oval-drills.B.mm.xml
  6c36c50d6fd8fc4b77135437da1941556236512d4a37a622ebc3765451118188   34550  k10-oval-drills.C.in.xml
  aa4a46a4cdf72d86ca855ce8199350a1f3b704cf4163c92e6929a4b48e8ddcb0   34188  k10-oval-drills.C.mm.xml
  b5570dfefb6fbb25030fe43961cb27a688b8d403de415e640020b5276e182744   27198  k10-model-placements.B.in.xml
  1ed987029ceecea17ed0ddab47d515ca6156ed3109f3c83d621ad21cdec623d1   27249  k10-model-placements.B.mm.xml
  15a625a8a93652f73dcca83145f9a50ebf423481f7b2eaaab3aa038b26830667   27348  k10-model-placements.C.in.xml
  7086f15c5093b35d529aea89611a3feb118f956ff359c0289d1526fd9742fb35   27405  k10-model-placements.C.mm.xml
  da8e179ab68568a4c255fee8d4c5db61e9a7f846d25371c81e017702e8a630f2   11555  k10-four-layer-stackup.B.mm.xml
  6bebc97d75784566cfccc90a3357a52d41407ddb0d859e92ce3081d04fe5b64d   11675  k10-four-layer-stackup.C.in.xml
  acb204c90d3fb7a92ec2ed19cedcb99656d910087a46675e5022b9b5001ea18c   11627  k10-four-layer-stackup.C.mm.xml
  2d4a33fd87e8f8c82e88056c674bdc5f7b218b6ff5997b51fb97b9dc30f7d056   16835  k10-one-zone.B.mm.xml
  f33a8d837fec5dc9280c76afccf1357450d5308385483ac78a026f1653bf92e2   16732  k10-one-zone.C.in.xml
  8d6782c576ad096a6d806bbd9fe796903dd4d098b1bb1e6e5824c063512f05fe   16907  k10-one-zone.C.mm.xml
  c03c99068a133a1074852041b9ee573a22d7e6cc7a4cfa8cfb4dbb46ccda66f4   40114  k10-via-fill.B.mm.xml
  7735a58621b247ebc4c8627c97db1d27b5020022a472db351085c1de157d8315   39976  k10-via-fill.C.in.xml
  9f16fe4d3b82ed0efd2120784b3b26cd58c1143256e2d6142079a8b2448b050d   40207  k10-via-fill.C.mm.xml
  04fc513e979b82c850b2ed5771c0365a8360e812d726c661f5643d15ae4bb3cc   15262  k10-outline-shapes.B.mm.xml
  c0629c508d79c49929e48059c3859d175f960da942188ad684a1804368daa35a   15346  k10-outline-shapes.C.in.xml
  6fc4c2e6ed3cef0fb240fc967480944aa1e02c2116a4634acd1b0c4ad4cac5c8   15334  k10-outline-shapes.C.mm.xml
  6e8f45a02e67a721abfbbcd496020eaa27c045cb98ec2307d8bb8c8be0724d68   94743  k10-drawings.B.in.xml
  63a4c280ee03e1b5dccc7a406a2c2d781a1d30ba533f5a2045e733461647b4bd   95763  k10-drawings.B.mm.xml
  a1da432a163ea5c56d16a209dd03fc166c789a8919b2b04efe8e4d0e0b63c296   96383  k10-drawings.C.in.xml
  2dd9160d713a32a66d1eaa96f48492a035a1fb31d5b2f9cd454c302d6af432e3   12529  line-styles.C.mm.xml

Program:  KiCad 10.0.9 (kicad-cli version reports 10.0.9), used as a program only, without a network.
Command:  kicad-cli pcb export ipc2581 --version <B or C> --units <mm or in> --precision 6 -o <board>.<B or C>.<mm or in>.xml <board>.kicad_pcb

What differs between the two units, over 38 such pairs of 19 boards: every length and coordinate is the
one in mm divided by 25.4 and rounded to six decimals, and the word MILLIMETER is INCH. Turns, counts,
sequence numbers, and material properties are the same text.

The line-styles export uses the numbers in
crates/kicad-pcb/tests/boards/line-styles.README.txt: lines from x=2 to x=14
at y=2 (dash), 4 (dot), 6 (dash-dot), 8 (dash-dot-dot), and 10 (solid),
all 0.2 mm wide. Model Y is the negative of those coordinates.
