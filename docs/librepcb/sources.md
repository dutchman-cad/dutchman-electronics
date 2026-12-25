# LibrePCB sources

We read LibrePCB projects. This page records which files we may learn the format from, and which we never open. See the [reader plan](plan.md).

## Verification status: December 24, 2026

We searched the public code-hosting site for repositories that name LibrePCB and state a license that CONTRIBUTING.md accepts for boards made by others (CC0 1.0, CC BY 4.0, or CC BY-SA 4.0).

### What we never read

- **LibrePCB's program source** (GPL-3.0), and the developer documentation that is generated from it.
- Every other repository of the project under a copyleft license or with no stated license. `librepcb-example-projects`, for example, states no license, so we did not open it.
- Any other reader or writer of the format, under any license.

### Documentation

| Page | Publisher | Terms as found | Decision under LEGAL.md |
|---|---|---|---|
| [Layers](https://github.com/LibrePCB/librepcb-doc/blob/d27c48f3adc598ace322c131e608da028c15e99f/modules/user-manual/pages/layers.adoc), LibrePCB user manual | The LibrePCB project | The repository's `LICENSE.txt` is CC0 1.0 Universal | Used, for what each layer is for. |

It is a page for users of the program and describes no file layout. We opened no page of the manual's developer section.

## Published boards

Each repository's own license file states the license in the table. We do not commit any of these files. They were downloaded into a folder outside this repository, pinned by commit. The SHA-256 is that of the `board.lp` file named.

| Board file | Repository | License | Commit | SHA-256 | File version |
|---|---|---|---|---|---|
| `projects/Gerber Test/boards/default/board.lp` | `LibrePCB/librepcb-test-data` | CC0 1.0 | `75e0fb8197dfd94d9a49149e55097a209c37a8bb` | `3234725b6ce6810cb693eca2f0deea6e60344125d1556ee0b42385012ebde623` | 2 |
| `projects/v1/boards/default/board.lp` | the same | CC0 1.0 | the same | `9fc5cc69a438ee496aede6a74076a491db6135c4191a2fa57e79a49886f3dfd9` | 1 |
| `projects/v0.1/boards/default/board.lp` | the same | CC0 1.0 | the same | `187655fe5641f9592d23c73abf2d9146b4b79d2cf46c5f4b7e6943530abf26c7` | 0.1 |
| `projects/Nested Planes/boards/default/board.lp` | the same | CC0 1.0 | the same | `42710b5e44d77950399c9eae103034a860de9ddb35c7e52364f89b826cdb01c3` | 2 |
| `projects/DRC/boards/checkvias/board.lp` | the same | CC0 1.0 | the same | `83777b49ffecb0edf96277b342cac584138b71a83dc5618cf622b85b16738165` | 2 |
| `boards/default/board.lp` | `LibrePCB-Projects/brushless-controller` | CC0 1.0 | `35174e04065f3259afa4b55ed2289ba83446df12` | `39c9cdd6c24912f51563b0f863bbd3cb94a8b70696251616abef714d651d56a2` | 0.1 |
| `boards/default/board.lp` | `ubruhin/can2usb` | CC0 1.0 | `98ab4e2b5748d66831249c76ce557c9c909db047` | `8b23d94f4f7dd9860ad65eac014a660257543ee56fa594dd90bc7c81083411b6` | 1 |
| `boards/default/board.lp` | `dbrgn/SwdAdapter` | CC0 1.0 | `cf17807ae3c39b619dfedb75de446fad49be5e44` | `8429c5c2da32f44eaf86662315f33a3083e855b46e56414958214ebad8f42cb0` | 1 |
| `boards/other_routing/board.lp` | `dbrgn/desklift` | CC BY 4.0 | `c350bcdb7576a7ef457b941d6035284957decb06` | `e3962e98a991e44458557143bdea2b4510a3f5da8e80a10009349bb4eb68d7e7` | 0.1 |
| `boards/default/board.lp` | `dbrgn/usbenv` | CC BY-SA 4.0 | `1266953bc909dcd2102076640db424e3a4c4f3f2` | `696323a53af4589e79a063098d14c388c47ffbcdcb1789fe2f9605381f2cb40c` | 0.1 |
| `boards/default/board.lp` | `hardillb/Zero-Clock-Board` | CC BY-SA 4.0 | `fa3aea05bfb063605c01532c8609c22ad0c31759` | `6d6d317a39cc11f592f197d04125e97045657af18e8de7041478199c46f52f78` | 0.1 |
| `boards/default/board.lp` | `jbrgn/flashlight` | CC BY-SA 4.0 | `e64eca6fbabbc6bedec36619efd13dea9c14f048` | `a9246f2ad18f9a0b7fb9febb60d3c98fef48792a0141dc02f36facc8d0db3242` | 0.1 |
| `boards/clock-singlehalt-mk1/board.lp` | `m4c0/m4c0-cpu` | CC BY-SA 4.0 | `5da6d2f0f5fee41803cef194bd16cdc8d0b9b715` | `6b68f2d6c151297f94a2d73b9f849bf3be3c0117dcedda715a08757b5fee94bb` | 0.1 |
| `boards/default/board.lp` | `wendyn-projects/c80cc` | CC BY-SA 4.0 | `e795db8b45e3e5b9442359c797beaca5e4b8e665` | `4b5f4485d20912bebe3dc04ec12e6e1f0d90fef9e5af7a7fef49738a9ea2f7b9` | 1 |
| `boards/default/board.lp` | `iharuspex/2.35_tft_display_breakout` | CC BY 4.0 | `9b44d67bce38fe9f8bf2767dc982677792433290` | `c11a51139f9bcb8ff7acd0a46b706100298a19712fc1b20a05e0e13938d92454` | 2 |
| `boards/wroom/board.lp` | `pknessness/ESPmote_PCB` | CC BY-SA 4.0 | `9bbd2b15bc58f92dd3e3f8f0f15e5ab5a5ee1c62` | `aef22d1bbe5fd00117e7f2c77578b6343f1fcc81abd83431fadf200da052f473` | 2 |
| `projects/fl-pengo/boards/default/board.lp` | `emeric-martineau/fl-pengo` | CC BY-SA 4.0 | `b655e5e584f4561e0409c4601f57b7ae13484197` | `afaedcbc0f06ac169be680a213f3e3bb454d00327b247cb43331826326ca3906` | 1 |
| `resources/workspace/projects/My_first_project/boards/default/board.lp` | `LibrePCB/librepcb-doc` | CC0 1.0 | `d27c48f3adc598ace322c131e608da028c15e99f` | `61efbe255eb473acc41dfe615aa1bcafd1fd22b3fb3bbc0605b3154c9326a15b` | 1 |

Archive form: `https://codeload.github.com/<repository>/tar.gz/<commit>`. From these repositories we opened the LibrePCB project files and the Gerber and drill files that the projects publish beside them, no firmware and no scripts. The other boards of the `DRC` project were used only to count records.

`librepcb-test-data` is the project's published test data. It holds data only, its license file is CC0 1.0, and nothing in it is program source. The README of each of its projects says "No license set.", the line that the program puts into the README of a new project. We go by the `LICENSE.txt` at the root of the repository, which puts all that is in it under CC0 1.0, and we commit none of the files.

### Why three of them matter most

- The board `Gerber Test` comes with the Gerber and drill files that the program writes for it (`unittests/librepcbproject/BoardGerberExportTest/expected`). It shows what a number in the board file means as copper, mask, paste, and holes.
- The projects `v0.1`, `v1`, and `Gerber Test` hold the same board in the three file versions. Comparing them shows what changed between the versions.
- `brushless-controller`, `can2usb`, `desklift`, `2.35_tft_display_breakout`, and `ESPmote_PCB` also publish Gerber files, so the same facts are checked on real boards.

## Our own test boards

The reader's tests use small projects that we wrote by hand in the observed form, under CC0. No line of a published board is copied into them.
