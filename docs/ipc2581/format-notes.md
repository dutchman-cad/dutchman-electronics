# Measured export observations

Our evidence is the eleven CC0 XML exports in crates/ipc2581/tests/boards,
not the standard, schema or exporter source.

F1 has root IPC-2581, namespace http://webstds.ipc.org/2581 and revision C.
CadHeader and dictionaries declare MILLIMETER. F1 profile corners are
(100,-100), (150,-100), (150,-130), (100,-130): the exported frame already
matches x=100+X, y=-(100+Y). We retain these coordinates without reflection.

F2 Profile tessellates its corner and circle, including a circle approximation
that differs from the measured radius by about 0.0026 mm. Edge.Cuts instead
contains Line startX/startY/endX/endY and Arc with centerX/centerY and
clockwise=true: the arc goes from (146,-100) to (150,-104), radius 4.
We use this exact connected outline. DictionaryUser EntryUser Circle diameter=3
and the Edge.Cuts UserPrimitiveRef at Location (110,-115) retain the exact
circle; we match that circle to its profile cutout. Other cutouts are closed
PolyBegin/PolyStepSegment chains. We never fit arcs to tessellation.

F1 and F10 Stackup overallThickness is 1.60. StackupLayer sequence orders
layerOrGroupRef entries; Layer layerFunction and side describe their roles.
F10 positive thicknesses are 0.01, 0.035, 0.2, 0.0175, 1.075, 0.0175,
0.2, 0.035, 0.01. Zero-thickness silk/paste entries do not create planes.
We retain positive physical layers with depth and thickness in Board.layers;
Board.stack cannot retain a full dielectric table. No heights follow names.

Every unused element kind receives one counted note, including containers,
material properties and bookkeeping. HistoryRecord in F1/F2/F10 records export
time and program; we count it too. No external resource is loaded.
