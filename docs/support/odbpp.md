# ODB++ support

Step 1 of [our plan](../odbpp/plan.md). We learn the format only from our own CC0 exports
(see [sources](../odbpp/sources.md) and [format notes](../odbpp/format-notes.md)).

We recognize an ODB++ job given as a folder, or as a ZIP holding the same tree, by its
`matrix/matrix` and `misc/info` files. They may lie in the folder itself or in its one
subfolder. A `.tgz` is not read, so it is not detected.

`detect` names the job (`odbpp`). `layers` lists every layer of the job's matrix in row order,
with its matrix type (`SIGNAL`, `SOLDER_MASK`, `DRILL` and the like). We read millimeter
exports only; other units are refused as not yet supported.

We do not read the outline, copper, drills, parts, silkscreen or mask yet, so `read` refuses a
job and says so, and every layer is listed as left out. The job information and matrix are
read with bounded sizes, line lengths and counts; keys and blocks we do not use are counted.
This coverage is established from our eleven exports, not from general ODB++ compliance.
