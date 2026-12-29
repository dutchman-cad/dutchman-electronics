# Questions and answers

## 1. Is my board uploaded anywhere?

No. The program works on your computer, and sends no board, no parts list, and no usage data.
`convert` needs no internet connection. One case is special: for a `.tsx` file it starts the tscircuit
command that you installed, and what that program requests is its own.
[The privacy page](../privacy.md) lists every network request of all commands.

## 2. Can it change or damage my original file?

No. Your file is only read. The program also refuses to write over the board that you convert.

## 3. Which files can I convert?

| From | File |
|---|---|
| Altium | `.PcbDoc`, or the project (`.PrjPcb`) |
| Eagle 6 to 9, and Fusion Electronics | `.brd` |
| KiCad 4 to 10 | `.kicad_pcb` |
| Gerber | The folder or a ZIP file, by the name of one file |
| IPC-2581 | `.xml` (version B or C) |
| ODB++ | The folder, or a ZIP or TGZ file |
| tscircuit | `.circuit.json`, or `.tsx` |
| EasyEDA Standard | `.json`, but only the board's outline and cutouts so far |
| LibrePCB | The project folder, `.lpp`, `board.lp`, or `.lppz` |
| GenCAD 1.4 | `.cad` |
| Fritzing | `.fzz` or `.fz` |

For the last three, read [LibrePCB, GenCAD, and Fritzing](librepcb-gencad-fritzing.md) first.

The program looks at what is in the file, not only at its name.

## 4. What can I convert to?

A KiCad 10 board (`--to kicad`), a tscircuit Circuit JSON file (`--to tscircuit`), or our own neutral
document (`--to neutral`). There is no way to Altium, Eagle, or Gerber. For Gerber files, open the new
board in KiCad and export them there.

## 5. Does the schematic come along?

No. We convert the board only. Without a schematic, KiCad can't compare the two, but you can still
change the board and make files for the board maker. For a KiCad schematic, the command
`schematic board.kicad_sch` lists its parts and nets. It converts nothing.

## 6. Which KiCad version do I need?

KiCad 10. Older versions can't open the new board.

## 7. Where are my 3D models?

In the folder `3dmodels` beside the new board. Keep it there. A part without a model in your file has
none in the new board. For a part that is only an outline with a height in Altium, we make a simple
body.

## 8. Why does a part have no 3D model?

These are the usual reasons, and the report names the parts:

- The board only links the model, and we can't find that file.
- The model isn't a STEP file.
- The part comes from a format without 3D models: Gerber, IPC-2581, ODB++, or GenCAD. In an Eagle
  `.brd` file, they aren't included either, and we don't read them from LibrePCB.

You can give parts your own STEP files with [a table](../../README.md#your-own-table-of-3d-models)
and `--model-map`.

## 9. Why do the letters look different?

The new file names a font, but doesn't include it. Install that font on your computer, and open the
board again. Texts in Altium's own line letters are drawn with KiCad's line letters, so they always
look a little different.

## 10. Why is a text on the copper missing?

Other letters could touch other copper and make a short. We leave such a text out unless its font is in
your file. The note gives the text, its height, and its place, so that you can type it again.

## 11. What are nets named `Net-1` or `GND_2`?

- `Net-1`: the net had no name in your file, and KiCad needs one. In Gerber files without net names,
  all copper that touches gets such a net.
- `GND_2`: two nets in your file had the same name. We keep them apart.

The report lists them as `(renamed)`. Copper that is on no net stays on no net.

## 12. Why did a net disappear?

KiCad 10 keeps a net only where something is on it. A net without a pad, track, via, or zone loses its
name. No copper is lost.

## 13. Why can't I fill my pours again?

Those pours are fixed copper, not zones. We do this when we can't read every setting, because a wrong fill
could open a connection. [The Altium guide](altium-to-kicad.md#7-check-the-pours-first) says how to work
with them.

## 14. Why does KiCad find so many rule violations?

See first whether `board.kicad_pro` lies beside the board and has the same name. Without it, KiCad
uses limits of its own. Then compare File → Board Setup with your original: rules that we couldn't
read are missing there, and the report names them.

## 15. I have a project with several boards. How do I pick one?

For an Altium or LibrePCB project, give the project, and name the board with `--board`:

```sh
./dutchman-electronics convert product.PrjPcb --board main --to kicad --out main.kicad_pcb --notes
```

If you leave `--board` out, the message lists the boards to choose from.

## 16. It says that a file already exists. What now?

Nothing was written. Choose another name after `--out`, or add `--force` to replace the files of the
earlier conversion. `--force` also replaces a board that you changed in KiCad since then.

## 17. Can I send the converted board to the board maker?

Go through [the ten checks](check-a-converted-board.md) first. A converted board is a good start, but the
report can name things that you have to set again, such as vias that must be filled.

## 18. Can I convert several boards at once?

Not with one command. Run the command once for each board, and give each its own folder.

## 19. What should I send when something is wrong?

Open an [issue](https://github.com/dutchman-cad/dutchman-electronics/issues). Everybody can read it, so
**never attach a customer's board, your employer's board, or anything that is private**. Send this
instead:

1. The version: what `./dutchman-electronics --version` prints.
2. The command that you typed, and the last lines in the terminal.
3. The line of the report or the note that is about the problem. Take out names that nobody should see.
4. What you expected, and what you see in KiCad.
5. If you can, a small new board of your own that shows the same problem. One part or one pour is often
   enough.

## 20. How do I find private words in an Altium file?

A board file can hold folder paths, names, and e-mail addresses. This command looks for them, and for
any word that you add with `--watch`:

```sh
./dutchman-electronics privacy-check board.PcbDoc --watch "Your Name" --watch "Your Company"
```

Its last line begins with `clean` when it finds nothing. It reads Altium files only. The converted board can hold the
same words, for example in a text or a part's field, so look through that too.
