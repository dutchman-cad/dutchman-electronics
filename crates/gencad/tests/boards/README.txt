Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

GenCAD 1.4 exports of our own CC0 test boards, the proof for the reader in crates/gencad
(docs/gencad/format-notes.md says what each one shows).

Program:  KiCad 10.0.9 (each file says so in its USER line), used as a program only.
Command:  kicad-cli pcb export gencad [options] -o <name>.cad <board>.kicad_pcb
Script:   fixtures/gencad/export.sh makes every file here again.

The boards were exported as committed; none was saved again first. K/ stands for
crates/kicad-pcb/tests/boards, where <board>.README.txt has the numbers of each board. The three
boards in sources/ are described in sources/README.txt.

Every option that is not named below was off. The options, from the program's own help:
  --flip-bottom-pads      Flip bottom footprint padstacks
  --unique-pins           Generate unique pin names
  --unique-footprints     Generate a new shape for each footprint instance (do not reuse shapes)
  --use-drill-origin      Use drill/place file origin as origin
  --store-origin-coord    Save the origin coordinates in the file

SHA-256 of the exports:
7216a27b3c605baba165abd71eab55d75ad91fa5f5023f02dc21c5deada9af5d  gencad-negative.cad  from sources/gencad-negative.kicad_pcb, options: none
687953fe65397d75533078c069ff8e7aa515c0698c7b74bbe5db7d7e0e643df1  gencad-origin.cad  from sources/gencad-origin.kicad_pcb, options: none
3380dc80a37e59bccb65b7a8b56d4718fae1c1e8c7914a69b8a221a4db8e0230  gencad-origin.stored.cad  from sources/gencad-origin.kicad_pcb, options: --use-drill-origin --store-origin-coord
c40cff6f01295c47b98c5814ca08ab4d202afff3d0796a306d36190f3b286948  gencad-origin.used.cad  from sources/gencad-origin.kicad_pcb, options: --use-drill-origin
4af50d1e8f8538e5334323d3944030f5091857ff5a012d739a13c865dcaf3f84  gencad-turned.cad  from sources/gencad-turned.kicad_pcb, options: none
2c43dc475898a47359a3ecafc643b40ea715757dc084cede4c7d83ffb41dba92  k10-all-features.cad  from K/k10-all-features.kicad_pcb, options: none
8eb8a6e143a05a5a3611206bedaabb744de84e2fa1701aac6b5ced732b6d0ae3  k10-bare-openings.cad  from K/k10-bare-openings.kicad_pcb, options: none
0f37d1da7121e794452b89efc8d579a350fa3e432fd6444e3ef6e222d70701b5  k10-bare-openings.pins.cad  from K/k10-bare-openings.kicad_pcb, options: --unique-pins
439a7dd0a35391e894d222000be69a72257c7ad1247918fe05bfd9ccb448e24e  k10-buried-via.cad  from K/k10-buried-via.kicad_pcb, options: none
cc715cc3cdb39b82cccf69075a2063708109e30121330d8bcc483c6cf549136e  k10-copper-nets.cad  from K/k10-copper-nets.kicad_pcb, options: none
b6eeffef28f0379aec12b741377653d86a4be75e5383abdf608b173d46000723  k10-empty-outline.cad  from K/k10-empty-outline.kicad_pcb, options: none
3ccc6b256ec878fc16d1bab00ecfbfa1fda396518e630639630e5a282bf5ab0d  k10-four-layer.cad  from K/k10-four-layer.kicad_pcb, options: none
876c0acc0962b711a8e9a7339b9591a57ba6c889cb9ef3c8f15352328319e991  k10-mask-faces.cad  from K/k10-mask-faces.kicad_pcb, options: none
e545fc954575898b42e397cf702f777db4555265cb7586ba844c26e5d9a3544e  k10-one-bottom-resistor.cad  from K/k10-one-bottom-resistor.kicad_pcb, options: none
6c380bebc0a58eb0556e9d23005ed308dd330e7af8cd42f95a4566d01bcd1543  k10-one-bottom-resistor.flip.cad  from K/k10-one-bottom-resistor.kicad_pcb, options: --flip-bottom-pads
63119936f3bbfade6bb49197d9f47c22720638e7d3cf83f30e7daa65e12d02b5  k10-one-bottom-resistor.shapes.cad  from K/k10-one-bottom-resistor.kicad_pcb, options: --unique-footprints
4f62697ac9c42b296516d43e3982f76aa1e90bd626dffd1691b27939170b3c0d  k10-one-resistor.cad  from K/k10-one-resistor.kicad_pcb, options: none
20ff10129a52aea9ff7231751609508a59f5ad9759561fdfb4d8d094cd3d45bf  k10-one-thru-hole-pads.cad  from K/k10-one-thru-hole-pads.kicad_pcb, options: none
8f852986842a18f0797bf923c63c7b3ab24f701b30aac7f0610a92538285bf95  k10-one-track-arc-via.cad  from K/k10-one-track-arc-via.kicad_pcb, options: none
534b455538e8296eb02c2df8a10c2877adf3bd03015359d1a4eca616566667d9  k10-one-zone.cad  from K/k10-one-zone.kicad_pcb, options: none
e5a44593b90ef02097547ba5581bc3e756ea93676df60c576fba6250481fc219  k10-outline-shapes.cad  from K/k10-outline-shapes.kicad_pcb, options: none
87b26f05567b894e1e36175e6cd74719e83c024e2f1c3ff41fb77b825bf8350f  k10-oval-drills.cad  from K/k10-oval-drills.kicad_pcb, options: none
619281817e54a058f9cc1415e70705307b97a0282e18156f429c85bc59520c21  k10-oval-drills.flip.cad  from K/k10-oval-drills.kicad_pcb, options: --flip-bottom-pads
ae63139b1da9405d92bd5fb282882fe1500562d28739bd1d72af8bd3e6a7147a  k10-pad-shapes-turned.cad  from K/k10-pad-shapes-turned.kicad_pcb, options: none
462ecaa5fb9f93fb6c00812086e41aba364f2ec45a4e66621d429fd5acd711f2  k10-pad-shapes.cad  from K/k10-pad-shapes.kicad_pcb, options: none
8bda7c0dcb75f06edf818fa4d15c6f16912bff6247ac7502bdc2d7d7936557ad  k10-padstack.cad  from K/k10-padstack.kicad_pcb, options: none
ccd124f4c8b83be6553ff6fe5577ae004c024192745e2fbc43c2bde1980f6af6  k10-round-drill-offset.cad  from K/k10-round-drill-offset.kicad_pcb, options: none

SHA-256 of the boards they come from:
3e710b1b49824b120650db2f26eb7d72e650ec3e95070f0eeb04acc3d238c5da  K/k10-all-features.kicad_pcb
a20c507c8b9e958fbe09566316a789aa3cf79cbd390c3d3f57bbaf11856065c5  K/k10-bare-openings.kicad_pcb
d18db609da34080e7bb6ea09c7dffcb725d4278ec2a0c7fa4c344475d0e4795c  K/k10-buried-via.kicad_pcb
653a76084b47ece400c51ed819232e1d5add4fcffaa54615f2460b9770d709bf  K/k10-copper-nets.kicad_pcb
ae1dc33535ae48986f886e0c6c0330dbd055479dd4055c5d7da603530497a9b6  K/k10-empty-outline.kicad_pcb
bbcc36885cbe70fe1f8a64468181266f0ba6af28db32ddd25299b59d5daf745a  K/k10-four-layer.kicad_pcb
0a363ba8cf9a994d48c3a1669fa0bd9831ba9ad639664c4b0ba8d53e8d2b6bdf  K/k10-mask-faces.kicad_pcb
bacbd5794423d3173af9ccb068fab2a3b2c71dbd2b07e3ae055053b5e1a18a84  K/k10-one-bottom-resistor.kicad_pcb
4c0d36522b8301094123637777858b254146a3d569f5877746849b1a83677c7b  K/k10-one-resistor.kicad_pcb
96ea2ef07044c3e7fac41e1833fca2be89efd2d03e3c7f441fa0b7db6ace1a78  K/k10-one-thru-hole-pads.kicad_pcb
6360a686dbe6981c66354389f9b3614ea2265f4997eb60207d778c9feeb50d4b  K/k10-one-track-arc-via.kicad_pcb
fc2bf2d62d41742c6aa25534b2adc9e0a5bedce1f1f653d52b645e48788db51c  K/k10-one-zone.kicad_pcb
f3762aef96cbf20c065131a762a328674dce91d87aed7221533a0388eeac77d5  K/k10-outline-shapes.kicad_pcb
83374e97c6ee5ce25eaf63b2f61a98df5bc017ad95cee42e540911e3cd9be5c0  K/k10-oval-drills.kicad_pcb
bdd8fa162aa1e9ef38e6106edbcdf5c2ccfc9064cb163b35f7af574bc185de16  K/k10-pad-shapes-turned.kicad_pcb
18fbd77365e8ec94cdf669b50a78dd14a7fcccb0c423a186b8b87788a9413b2a  K/k10-pad-shapes.kicad_pcb
7c42ffbd8de83a7de6c02c28b950f30f5ecd57b48febd07eb6b8d7dae8c8be22  K/k10-padstack.kicad_pcb
c7c0d35279f594ea67f56d6385a5bb0b1146abd7177ed2204491c7c000a03567  K/k10-round-drill-offset.kicad_pcb
9a7af2659c80019e2f1bc96f60b7b68cb6afa98e43adddab5815135db48ec6e8  sources/gencad-negative.kicad_pcb
bc9f9b9d1ec3365afe0e7f7b60498a104573d0761e2dde7f8b0a047502a1df9c  sources/gencad-origin.kicad_pcb
2866f941df3dcd4ba83b75edde5a6c7c0080221fc7bd5e5288ffe5717b0722fc  sources/gencad-turned.kicad_pcb
