# Third-party material in the tscircuit support

Dutchman Electronics draws the generic 3D bodies of tscircuit parts (`crates/dutchman-electronics/src/tsc_bodies.rs`
and `tsc_bodies/`) as a port, to Rust and to exact STEP solids, of the body generator of jscad-electronics, and takes
the default sizes of footprint strings (pin pitch, lead length, body width of `soic8`, `qfp44`, ...) from tscircuit's
footprinter. Both are MIT licensed. The Circuit JSON element definitions kept in `third_party/circuit-json/`
are ISC licensed. Their notices follow, as the licenses require.

## ATTRIBUTION

| Source | Repository | Version used | License |
|---|---|---|---|
| jscad-electronics | https://github.com/tscircuit/jscad-electronics | commit `92900cbe9f8ca21981c398da21d1e744cdef3b1d` (`lib/*.tsx`, `lib/materials.ts`, `lib/utils/*`); installed 0.0.243 for the lead-profile fix, native pit construction (`dist/index.js`, `lib/ChipBody.tsx` section), and native volume checks | MIT, Copyright (c) 2024 tscircuit Inc. |
| circuit-json-to-gltf | https://github.com/tscircuit/circuit-json-to-gltf | 0.0.169 (CAD-to-scene rotations, model origin registration, OBJ preference, and inline material dialect) | MIT, Copyright (c) 2024 tscircuit Inc. |
| footprinter | https://github.com/tscircuit/footprinter | 0.0.451 (default sizes of the footprint strings, read as data) | MIT, Copyright (c) 2024 tscircuit Inc. |
| alphabet | https://github.com/tscircuit/alphabet | 0.0.25 (the silkscreen font's stroke glyphs and metrics, `crates/tscircuit-json/src/alphabet.rs`) | MIT, Copyright (c) 2024 tscircuit Inc. |
| circuit-json | https://github.com/tscircuit/circuit-json | commit `878683fc6c22e787b35c9257f05a0a62e7a43417` (the element definitions in `third_party/circuit-json/`, kept as the reference for the tscircuit writer; not compiled) | ISC, Copyright (c) 2024 tscircuit Inc. |

What comes from them: the dimensions and construction of the chip bodies (01005 to 2512), SOIC, TSSOP, MSOP, SOT-23,
SOT-23-5, SOT-223, SOD-123 (including its flat variants), DIP, QFN, QFP, TQFP, LQFP, pin headers, female headers, and
SMD LEDs; the colors; the S-shaped gull-wing lead; the roughness of each material; and the footprint strings'
default sizes; the silkscreen font's glyphs, pen width, advance, and line pitch. What is ours: the Rust code, the exact convex-hull and plane-cut solids, the STEP writer, the
checks against tscircuit's own export. Where we drew a body differently from the source, the part's notes say so.

### jscad-electronics

MIT License

Copyright (c) 2024 tscircuit Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

### footprinter

MIT License

Copyright (c) 2024 tscircuit Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Models linked by URL

A tscircuit board may link 3D models by URL (usually `modelcdn.tscircuit.com` and `modules.easyeda.com`). We download
such a model once, with the rules in `docs/privacy.md`, and use it in the package. We do not redistribute those
models, and nothing downloaded is added to this repository.

The CAD frame conversion also follows observations of the installed MIT-licensed
`circuit-json-to-gltf` renderer (`loadCadComponentBox`, `getMeshOrigin`, and
`COORDINATE_TRANSFORMS`). Its MIT notice is identical to the tscircuit Inc.
notice reproduced above and applies to that source as well.

### alphabet

MIT License

Copyright (c) 2024 tscircuit Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

### circuit-json

ISC License

Copyright (c) 2024 tscircuit Inc.

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH
REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY
AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT,
INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM
LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR
OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
PERFORMANCE OF THIS SOFTWARE.
