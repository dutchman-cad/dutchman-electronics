# Unreleased

- We now show a `bodies` count in text and JSON layer listings. Altium extruded and STEP-model bodies count on their stored layer, so a layer holding only a 3D body is distinguishable from an unused layer. KiCad models have no layer field and Gerber has no 3D bodies, so their counts stay zero.
