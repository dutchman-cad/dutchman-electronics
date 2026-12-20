# EasyEDA Standard reader: sources

The EasyEDA reader (`crates/easyeda`) is derived only from three boards committed under
`crates/easyeda/tests/boards/`. We worked out the layout by comparing these files with each
other, and with the numbers their README.txt files give from the projects' own Gerber exports.
We used no format page, no converter, and no earlier EasyEDA code or notes.

| Board | License | SHA-256 of the board file |
| --- | --- | --- |
| `bourns-rc-filter` ("Bourns 601 Series - RC Network T-Filters", Alexandre Marcoux) | CC BY 4.0 | `b79253145ae9f503e408d2ebb9dc053b100d861df2bc6fcae2fce84c3a7eb1a2` |
| `hitbox-controller` ("Cheapbox", nitsuboy) | CC BY 4.0 | `506458d1f128e00429702a64ccc2bd813c53431a0eb10b0c2a3b987c0c4aa2ed` |
| `scsi-terminator` ("Internal-SCSI-Terminator", Stephen Arsenault) | CC BY 4.0 | `4ee766c0431cd4993c2268e7fabc270c49dddc925e55bb2cdd8d4b2e0fc897e4` |

Each board's folder has a README.txt with its source address, commit, and attribution line, and
a copy of the license text. We did not change the board files. Where a README.txt gives the
numbers of the project's Gerber export, the reader's tests compare against those numbers.
