# STEP names

We use the same naming rule for every input format. A package separates a reusable
model from the placed parts that use it. Names are labels; identities are the
package model ID and the STEP entity number within its file.

| Object | PRODUCT name | MANIFOLD_SOLID_BREP name |
|---|---|---|
| Board substrate in `board.step` | Board model name, or input file stem when blank | Same as PRODUCT, including disconnected substrate islands |
| Generated part body in `model-N.step` | `model-N` | `model-N`, including each solid of a body |
| Plated barrels in `plating.step` | `Plating` | `Plating`, including merged linings and edge linings |

We remove a final `.circuit` from the fallback file stem. Generated model numbers
start at 1 in encounter order. Equal bodies share a model file, so a body does not
carry one placement's designator. Imported STEP assets retain their original
PRODUCT and solid labels; they may contain several products. We do not rename
those labels when copying an asset into a package.

We keep designators in the manifest's part `name`. We trim surrounding whitespace,
use `Part N` for a blank designator (N is its one-based placement position), and
reserve `Board` and `Plating`. For duplicates we try `name (2)`, `name (3)`, and so
on until the name is unused. Several bodies in one STEP file may have the same
label: their `#number` entity references distinguish them. Consumers must not
use a solid label as a unique key.

## STEP string spelling

We enclose strings in apostrophes. Printable ASCII stays unchanged except that
an apostrophe becomes `''` and a backslash becomes `\\`. Other Unicode scalar
values use `\X2\hhhh\X0\` (four uppercase hexadecimal digits) through U+FFFF,
and `\X4\hhhhhhhh\X0\` (eight digits) above U+FFFF. Control characters use the
same escapes. We preserve characters without normalization or replacement.
For example, the label `R'é` is written `'R''\X2\00E9\X0\'`.
Literal backslashes are doubled even when followed by text resembling an escape.
Manifest strings follow JSON escaping instead.

This rule preserves existing ASCII output. It fixes the previous replacement of
non-ASCII characters with underscores in generated STEP strings.
