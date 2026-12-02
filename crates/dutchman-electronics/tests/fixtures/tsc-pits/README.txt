Native generic-body reference surfaces, generated for Dutchman Electronics.

Source: MIT jscad-electronics 0.0.243, dist/index.js, lib/ChipBody.tsx section;
jscad-fiber 0.0.93, dist/model.js; @jscad/modeling 2.13.0.
The tscircuit Inc. MIT notice is retained in THIRD-PARTY-tscircuit.md.
We generated native.json with generate.mjs from an existing offline installation.
These are generated generic bodies, not customer boards or imported board data.

Each case stores its complete input props (mm) and outward polygon vertices after
applying geom3 transforms. ChipBody defaults: above surface 0.15, taper 0.12,
face ratio 0.75, straight height ratio 0.5, notch radius min(width,length)*0.12,
notch center (0,length/2-radius*0.25,height), notch height 0.25.
JSCAD's cylinder defaults to 32 sides, starting at +X. We preserve these planes
in STEP, including their intersection with the sloped upper body, rather than
substituting an analytic circle or moving the pit into the top.

Derived volumes: sum dot(a,cross(b,c))/6 over each face's triangle fan:
soic8:   12.217383806741516 mm3
msop8:    9.062660800687555 mm3
sot23:    3.812268941969983 mm3
sot23_5:  5.084022607271775 mm3
SOIC leads: 8 * 0.26486978732874683 = 2.118958298629975 mm3.
SOIC total: 14.336342105371491 mm3 (native reference rounds to 14.3363421).

Tests compare the oriented volumes to 0.0001 mm3 and bidirectional surface
samples to 0.001 mm. Samples include every corner and an eight-division
barycentric grid on every triangle fan. The cutter's finite planar definition
is shared with the native source; the surface check is sampled, not a formal
continuous Hausdorff proof. STEP serialization independently checks every edge
is used twice in opposite directions. No existing volume expectation was
changed: the new references replace the previous test of deliberate movement.
