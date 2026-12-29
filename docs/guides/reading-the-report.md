# Reading the report

Every conversion ends with a report. It says what didn't come along and what came along differently.
A long report isn't a failed conversion: most lines are about details. This page shows how to find
the few that matter for your board.

## Did it work?

Look at the last lines in the terminal.

- Lines that begin with `wrote` name the files that were made. The conversion worked.
- Without such a line, nothing was written. The last line says why.

## The first line

The first line gives a count:

```text
11 things did not carry over to KiCad, or only in part:
```

Or everything came along as far as we can tell:

```text
No losses to report for KiCad.
```

## The lines below it

This example comes from one of our tests:

```text
11 things did not carry over to KiCad, or only in part:
     5  zones
     4  left out when reading the board:
            4 dimensions
     1  layer details: Top
     1  zone tie
Add --notes to write every note to a file.
```

Read it like this:

- **The number** says how many things the line is about. The largest number comes first, so the most
  important line isn't always at the top.
- **The words** say what kind of thing it is. `zones` are whole zones. `zone tie` is one detail of a
  zone; the zone itself is there. `layer details` works the same way.
- **The names** after the colon are examples, at most three. Another test gives
  `6  pads: R1, R2, R3, and 2 more`.
- **`left out when reading the board`** is about things in your file that we couldn't read, whatever
  you convert to. Each has a line of its own in plain words.
- **`read with a warning`** is about things that we read but aren't sure about.

A word in brackets after the kind says what happened:

| After the kind | What happened |
|---|---|
| nothing | It isn't in the new board |
| `(approximated)` | It's there with a slightly different shape, such as short lines for an arc |
| `(simplified)` | It's there, but it can do less, such as fixed copper for a zone |
| `(renamed)` | It's there under another name |
| `(changed)` | It's there, and something about it differs or isn't certain |

Two more parts can follow:

- **`Also noted:`** Nothing is lost here. Read it once: it can say that a value wasn't in your file and
  which one was used.
- **`In the board data:`** These lines are about the file `board.board-data.json`, which says what the
  connectors, LEDs, and controls do ([board data](../board-data.md)). They don't change the board.
- **`In the source file itself:`** Copper of two nets already touches in your own file. The line gives
  the nets, the layer, and a place in millimeters. Check it in the program that you designed the board
  in. A net tie that you made on purpose is listed too.

## Which lines to read first

1. Everything under `In the source file itself:`.
2. Lines about nets, tracks, vias, pads, and copper areas. They can change how the board works.
3. Lines about design rules and net classes. They change what the design rule check finds.
4. Lines about drawings, texts, and layers. They change how the board looks.

## The notes file

With `--notes`, every note goes into a file beside the board. For `board.kicad_pcb`, its name is
`board.kicad_pcb.notes.json`. Open it with a text editor, or drag it into a web browser that shows
JSON files.

At the end of the file, `loss_counts` counts all notes by how serious they are:

| Word | What it means |
|---|---|
| `Dropped` | The named thing isn't in the new board |
| `Degraded` | It was changed, approximated, or replaced, or it may be wrong |
| `Info` | No loss that we know of |

These counts can differ from the number in the first line of the report. The report counts a thing
once, even when several notes are about it.

One of our own test boards, `k10-custom-rules.kicad_pcb`, has a file with custom rules beside it.
Its note reads, in part:

```json
{
  "code": "source.unsupported_dropped",
  "severity": "Dropped",
  "stage": "decode",
  "count": 1,
  "message": "The custom design rules in k10-custom-rules.kicad_dru are not carried over. To keep them, copy k10-custom-rules.kicad_dru next to the new KiCad board and give it that board's name, ending in .kicad_dru"
}
```

| Field | What it tells you |
|---|---|
| `message` | The note in plain words. This is the part to read |
| `severity` | One of the three words above |
| `stage` | `decode` when it happened while reading your file, `encode` while writing the new one |
| `count` | How many things the note is about |
| `field_paths` | Where the thing is in the board |
| `code` | A fixed name of the kind of note, for programs |

### Paths

A path is an address, read from left to right. `/boards/board/routes/copper-3` is one piece of
track. `/boards/board/rules/rule-0/constraint/max` is the largest allowed value of one design rule.
Numbers in a path begin at 0. The IDs, such as `copper-3`, are ours, so you won't find them in KiCad.
Look for a net, a part, or a place in the message instead.

To find all notes about one thing, search the file for its name, such as `R5` or `GND`.

The file also holds the paths of the files that you typed in the command. Look through it before you
send it to anybody.

## Stop when anything is lost: --strict

With `--strict`, the program writes nothing if anything is lost or changed:

```sh
./dutchman-electronics convert board.PcbDoc --to kicad --out board.kicad_pcb --strict
```

Our test board `one-resistor.PcbDoc` has one resistor, and even that is refused:

```text
--strict refuses a conversion that loses anything; nothing was written
```

You still get the report above that line. Notes under `Also noted:` and
`In the source file itself:` don't count as a loss. The option is meant for scripts that must not go
on after a loss. To look at a board, leave it out.

A script can also use the number that the program returns:

| Number | Meaning |
|---|---|
| 0 | Converted |
| 1 | Not converted. Nothing was written |
| 2 | A mistake in the command |
