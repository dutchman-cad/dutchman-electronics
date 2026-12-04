Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We wrote this synthetic Circuit JSON, OBJ, MTL and GLB for regression tests.
Board: 30 x 30 x 1.6 mm. J1 top OBJ, U1 bottom GLB (soic8 fallback).
Both footprints: (4,5), rotation 30 degrees. CAD positions: (7,8,+/-2).
CAD rotations: J1 (0,0,90), U1 (180,0,90) degrees; origin (1,0,0).
Mesh vertices: (1,2,3), (2,2,3), (1,3,3), (1,2,4) mm.
GLB stores these as unit-axis vertices with node translation (1,2,3).
Triangles 0,1,2 red (1,0,0); 0,3,1 green (0,1,0).
Viewer rotates Z, Y, X after subtracting origin. Vertex (1,2,3)
therefore becomes (5,8,5) for J1 and (5,8,-5) for U1, in the
board midplane frame. Package Z adds 0.8: 5.8 and -4.2 mm.
U1 has empty OBJ and whitespace-only STEP fields to exercise URL selection.
