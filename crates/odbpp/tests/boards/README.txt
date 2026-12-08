Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

ODB++ exports of our own CC0 KiCad test boards (docs/odbpp/fixtures.md). Each <board>/ tree has a
<board>.README.txt with its source, checksums, command and settings. They are exported with
KiCad 10.0.8 as a program only; the reader learns the format from these files alone
(docs/odbpp/sources.md says why the specification is not used).

All use the command

  kicad-cli pcb export odb --precision 6 --units mm --compression none -o <board> <board>.kicad_pcb

The help text of that command, from kicad-cli 10.0.8:

Usage: export odb [--help] [--output OUTPUT_FILE] [--drawing-sheet SHEET_PATH] [--define-var KEY=VALUE]... [--precision PRECISION] [--compression VAR] [--units VAR] [--check-zones] [--variant VAR]... INPUT_FILE

Export the PCB in ODB++ format

Positional arguments:
  INPUT_FILE        Input file 

Optional arguments:
  -h, --help        Shows help message and exits 
  -o, --output      Output file [nargs=0..1] [default: ""]
  --drawing-sheet   Path to drawing sheet, this overrides any existing project defined sheet when used [nargs=0..1] [default: ""]
  -D, --define-var  Overrides or adds project variables, can be used multiple times to declare multiple variables.
                    Use in the format of '--define-var key=value' or '-D key=value' [nargs=0..1] [default: {}] [may be repeated]
  --precision       Precision [nargs=0..1] [default: 2]
  --compression     Compression mode [nargs=0..1] [default: "zip"]
  --units           Units [nargs=0..1] [default: "mm"]
  --check-zones     Check and refill zones if required 
  --variant         The variant name(s) to output, can be used multiple times to specify multiple variants.
                    When specifying multiple variants, use ${VARIANT} in the output path to generate separate files for each variant.
                    When no --variant argument is provided, the default variant is output. [nargs=0..1] [default: {}] [may be repeated]
