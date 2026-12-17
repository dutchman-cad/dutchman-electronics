# EasyEDA sources

What we may learn the EasyEDA formats from, what we checked, and the boards we use. The
rules are in [LEGAL.md](../../LEGAL.md). Checked on 2026-12-17.

## EasyEDA's own format pages: not used

EasyEDA publishes a description of its Standard Edition document format at
`https://docs.easyeda.com/en/DocumentFormat/EasyEDA-Format-Standard/`, with sub-pages for the
schematic and board layouts and objects. The pages carry only "© 2026 EasyEDA All rights
reserved" and no license of their own, so the site's terms apply:

- Terms: EasyEDA Terms & Conditions, `https://easyeda.com/page/legal`, effective September 21,
  2026 (SHA-256 of the extracted text we read: `bea4d134db7a6d6589f8bdd693ce55db259c49efaae25770cd7a4478371d49d2`).
- Section VII says the content of the services is owned by EasyEDA, that documents may be
  viewed, printed, and downloaded "for personal, informational, and noncommercial purposes
  only", and that the content may not be modified, copied, distributed, published, licensed,
  sold, or used to create derivative works.
- The next paragraph forbids robots, scrapers, and other automated means to download content or
  projects from the services.

These terms restrict use, and the commercial release of a reader built on the pages would be a
derivative use. We therefore **do not use the format pages** for anything in this repository.
We also download nothing from OSHWLab or easyeda.com. A short brush with the first page is
recorded in [the provenance log](../provenance-log.md).

## What we use instead

1. **Openly licensed boards published by their makers on GitHub** (CC BY 4.0 so far; CC0 and
   CC BY-SA 4.0 are also accepted by CONTRIBUTING.md), downloaded from the maker's repository
   at a pinned commit.
2. **The Gerber and drill files the same makers published beside those boards.** They give
   the board's own numbers in millimeters, which is how we measured the unit and the
   origin without any description of the format.
3. Public standards where a rule is needed (the endpoint-to-center conversion of a circular
   arc, which is public geometry).

Never from easyeda2kicad, KiCad's EasyEDA importer, or any other converter or tool's code,
and never from KiCad's source tree.

## Boards committed

Each is in `crates/easyeda/tests/boards/<name>/` with `README.txt` (source, commit, SHA-256,
attribution, and the numbers measured outside our reader) and `LICENSE-CC-BY-4.0.txt`.
All three are EasyEDA Standard JSON, unchanged from the maker's file.

| Folder | Maker | License | Source, commit, path | SHA-256 |
|---|---|---|---|---|
| `bourns-rc-filter` | Alexandre Marcoux (alxlab-zone66x) | CC BY 4.0 | https://github.com/alxlab-zone66x/Bourns-601-Series-RC-Network-T-Filters @ f89b8391f0384a56ae8ce8b35bdf5ef91faacbb4, `easyeda/4120R-601-250_201L_pcb.json` | `b79253145ae9f503e408d2ebb9dc053b100d861df2bc6fcae2fce84c3a7eb1a2` |
| `scsi-terminator` | Stephen Arsenault | CC BY 4.0 | https://github.com/Stephen-Arsenault/Internal-SCSI-Terminator @ 66a3fad23dc2917c2ab300b81ec2c487ab26acfb, `Gerbers/PCB_Apple Internal SCSI Terminator.json` | `4ee766c0431cd4993c2268e7fabc270c49dddc925e55bb2cdd8d4b2e0fc897e4` |
| `hitbox-controller` | nitsuboy | CC BY 4.0 | https://github.com/nitsuboy/hitbox-controller @ ef9e9dbb90d38186b247ffa7dfb77f402cd68738, `pcb/easyEDA_pcb_and_wiring.json` | `506458d1f128e00429702a64ccc2bd813c53431a0eb10b0c2a3b987c0c4aa2ed` |

Gerber exports used only to measure (not committed):

| Board | File | SHA-256 |
|---|---|---|
| `bourns-rc-filter` | `gerbers/Gerber_4120R-601-250_201L_pcb_2022-05-12_v1.0.1.zip` at the same commit | `dd15341a9a5aa621036930f28c4ad7d2d184daf91b91aaf5348fc066f6256c8a` |
| `scsi-terminator` | `Gerbers/Gerber_Apple Internal SCSI Terminator.zip` at the same commit | `1d89262a87cd564fbe320921cef17ed43038c41c7547546b2c9e659a8a1f4828` |

## Candidates for later steps (not committed yet)

Found by the same rule (the repository's license is CC BY 4.0 or CC0, and the project is the
maker's own). Each needs its attribution, commit, and SHA-256 recorded before it is committed.

| Format | Repository | License | File |
|---|---|---|---|
| EasyEDA Pro `.epro` | https://github.com/mizuyoukanao/NS2SSD @ af67e91e23337d3ce70156b43b6378af69948df1 | CC BY 4.0 | `easyeda/NS2SSD.epro` (SHA-256 `7c09c488a71e0b0b073d28649e0b1962105f9a936d97e9bcef8f037657f2b2f8`) |
| EasyEDA Pro `.epro` | https://github.com/mikeymascatu/DigiNote @ 39509ac561d43813d5018907d60513212c97ad11 | CC BY 4.0 | `PCBs/Project-DigiNote_2025-11-26.epro` |
| EasyEDA Pro `.eprj`, `.eprj2` | https://github.com/sulaolab/EasyEDA-WM8904-mikroBUS @ eb301d9e9086bfd18a2c940b0834d97a60648cef, https://github.com/sulaolab/EasyEDA-MPQ6612A-mikroBUS | CC0 1.0 | `WM8904_mikroBUS_05/WM8904_mikroBUS_05.eprj`, `MPQ6612A_mikroBUS_01/MPQ6612A-non-D_MikroBUS_01.eprj2` |
| EasyEDA Pro `.eprj2` | https://github.com/dariusjlukas/CP2102C-USB-to-UART | CC BY 4.0 | `CP2102C-USB-to-UART.eprj2` |
| Standard `.json`, more makers | none found yet under an accepted license | | |

Most public Standard boards we found are under GPL, AGPL, or CERN-OHL, or carry no license;
those are not accepted (CONTRIBUTING.md), so we did not use them.
