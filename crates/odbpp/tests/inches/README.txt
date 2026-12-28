Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

ODB++ exports in inches of our own CC0 KiCad test boards. Each <board>/ tree has a twin: the export of
the same board in millimeters. crates/odbpp/tests/inches.rs reads both and compares every value.

Source:   ../../../kicad-pcb/tests/boards/<board>.kicad_pcb, whose numbers are in that board's README
Program:  KiCad 10.0.9 (kicad-cli version reports 10.0.9), used as a program only.
Command:  kicad-cli pcb export odb --precision 6 --units in --compression none -o <board> <board>.kicad_pcb
Written:  UNITS=INCH in misc/info and in each features, profile, components, eda/data, and tools file.
Left out: fonts/standard, the stroke font table KiCad writes into every export.
Tree SHA-256: over each file's path, a zero byte, its bytes and a zero byte, in sorted path order.

k10-four-layer-stackup/ (66 files, 6528 bytes)
  Twin:           ../boards/k10-four-layer-stackup/
  Source SHA-256: 33fcc0f0732f47e255b0aac332e33f2c573453d8d42aa36748f584cadff71466
  Tree SHA-256:   d45d8aff51093dd738a4601bd81dae4af20b8b6a8fd00b525d0fba07d02060df

k10-model-placements/ (62 files, 14415 bytes)
  Twin:           ../boards/k10-model-placements/
  Source SHA-256: 3cb53241366d16d2e09976642ab24739478d502a14e72c6afbde407406506e4c
  Tree SHA-256:   03a4cb6951ec8009b67f02ce860d0cd6ab0dd13065483aa7357eee0a410c4fd2

k10-one-track-arc-via/ (61 files, 7016 bytes)
  Twin:           ../boards/k10-one-track-arc-via/
  Source SHA-256: 6360a686dbe6981c66354389f9b3614ea2265f4997eb60207d778c9feeb50d4b
  Tree SHA-256:   52f7a1f15ab5fdd3f47181c74a53dca4f7d61815f0a5b435606b7ca3bcf50fee

k10-one-zone/ (61 files, 8620 bytes)
  Twin:           ../boards/k10-one-zone/
  Source SHA-256: fc2bf2d62d41742c6aa25534b2adc9e0a5bedce1f1f653d52b645e48788db51c
  Tree SHA-256:   a28c39169c73415e7a1eb7d48800523cb758a9221507fdf1907b470f402650a1

k10-outline-shapes/ (58 files, 7565 bytes)
  Twin:           ../boards/k10-outline-shapes/
  Source SHA-256: f3762aef96cbf20c065131a762a328674dce91d87aed7221533a0388eeac77d5
  Tree SHA-256:   cd27c122871f8c8d7c1244a1450ec5899cc00dc2fc74c8de1bcd4d15460e6d67

k10-oval-drills/ (68 files, 19816 bytes)
  Twin:           ../cases/k10-oval-drills/
  Source SHA-256: 83374e97c6ee5ce25eaf63b2f61a98df5bc017ad95cee42e540911e3cd9be5c0
  Tree SHA-256:   3858030054b3c6b67745bd7576073fd4ac04d0ce670e948b385276af178f6420

k10-pad-corners/ (38 files, 17455 bytes)
  Twin:           ../cases/k10-pad-corners/
  Source:         ../cases/k10-pad-corners.kicad_pcb
  Source SHA-256: 76fe21c9f7dc79ce9e3d39a8082bce9e8e2f4ddc2f468f0e845d38d39a74858e
  Tree SHA-256:   5d4c71eba07e2275592812cf17cec4237fa4159275b7a8218079be9a9ad0f0bc

k10-pad-shapes-turned/ (62 files, 24579 bytes)
  Twin:           ../cases/k10-pad-shapes-turned/
  Source SHA-256: bdd8fa162aa1e9ef38e6106edbcdf5c2ccfc9064cb163b35f7af574bc185de16
  Tree SHA-256:   349818951bc6fc8faa107116a4a0320217acbaddeda3c181e7b70bfe726caf05

k10-part-marks/ (42 files, 34222 bytes)
  Twin:           ../cases/k10-part-marks/
  Source:         ../cases/k10-part-marks.kicad_pcb
  Source SHA-256: c811902dd1aaeae1423614a4778f9e9aaa900b7b5232ddedba4d87dfb1d6b072
  Tree SHA-256:   ba64d4a5e6b2c6bb32417758c603c738627cd68cdba88b756fb87a49cfab2bba

k10-silkscreen/ (58 files, 7427 bytes)
  Twin:           ../boards/k10-silkscreen/
  Source SHA-256: f300c51f09d082d715ed8632508a93c9fbdf42d1719c42940d347dbeb5b30c9b
  Tree SHA-256:   3a6bfc796a87d2783c5f7a05ee152c9df30f6b9efc0d32ec9df9f82d7bf22fa3

k10-via-tenting-spans/ (79 files, 12573 bytes)
  Twin:           ../boards/k10-via-tenting-spans/
  Source SHA-256: 8b7b26d00f690edacbee46bfd902387af43704808e3773fe4d2a6e70f417519d
  Tree SHA-256:   01b19437c36c9546bc41275213759759f52c6f814620aea50c715a1ba9bb4775
