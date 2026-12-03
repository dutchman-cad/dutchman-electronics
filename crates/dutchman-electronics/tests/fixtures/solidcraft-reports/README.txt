Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We retained these STEP repros from packages of our original CC0 boards and JSON
excerpts from their SolidCraft CLI 0.54.1 eval reports (December 3, 2026).
JSON keeps bodies' name, closed, faces, kernel, volume_mm3 and notes, plus the
unchanged timeline and total objects. No validity field was present.

closed-board.json: all-features.PcbDoc, standard-conformal, board.step.
82 merged faces, 144 kernel faces, one shell, volume 2638.5699054641655 mm3.
sphere-seams.json: body-sphere.PcbDoc, standard-conformal, model-1.step.
touching-loops.json: k10-holes-point-touch.kicad_pcb, standard-conformal, board.step.
edge-gaps.json: k10-all-features.kicad_pcb, standard-conformal, board.step.
The latter report describes the original full board, not the reduced repro.

body-sphere.step is the unchanged model-1.step: radius 0.499999 mm, centered at
(0,0,0), two hemispheres sharing an equator split into two half-circle edges.
Expected volume 4*pi*r^3/3 = 0.5235956340119285 mm3. The small radius offset is
already in the package output. The known body-sphere board uses a 1 mm sphere;
see altium-pcbdoc/tests/boards/README.txt and its builder for the source dimensions.

k10-holes-point-touch.step is the unchanged board substrate, 50 x 30 x 1.51 mm
(core), x=100..150, y=-130..-100. Slot centers (110,-110), (113,-110), each
3 x 1 mm with 2 mm straight section and 0.5 mm end radius. The two boundaries
touch at (111.5,-110). Expected volume (1500 - 4 - pi/2)*1.51 =
2256.5880975465398 mm3. See kicad-pcb/tests/boards/k10-holes-point-touch.README.txt.

rounded-corners.step reduces k10-all-features board.step to the outer substrate:
100 x 70 x 1.51 mm, x=100..200, y=-170..-100, nominal corner radius 3 mm.
We removed the cutout/drill bounds from the top/bottom faces, removed their wall
faces from the shell, and retained only the resulting reference closure plus
product/representation/units. The eight outer walls, two cap outer loops and
all their geometric entities are unchanged. Corner circles reflect the board's
saved arc precision: centers (102.999999466,-167.000000534),
(196.999998827,-166.999998827), (197.000000534,-102.999999466),
(102.999997759,-102.999997759), radii 2.999999466, 3.000001173,
2.999999466, 2.999997759 mm. All arc endpoints lie on their circle and cylinder
within 0.000000001 mm, far below the STEP uncertainty 0.000001 mm.
Expected volume approximately (7000 - (4-pi)*9)*1.51 = 10558.334244162286 mm3
(to 0.001 mm3 for the saved arc precision). This reduced STEP has not yet been
replayed; edge-gaps.json is evidence for the full source only.
