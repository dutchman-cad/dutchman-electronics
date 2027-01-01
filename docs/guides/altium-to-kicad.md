# From an Altium board to KiCad

You start with a `.PcbDoc` file and end with the board open in KiCad. You need no
experience with a terminal. A terminal is a window where you type a command instead of
clicking a button, and you need one command here.

Your Altium file is only read. It is never changed, and nothing is uploaded.

## What you need

- Your board, such as `board.PcbDoc`.
- [KiCad 10](https://www.kicad.org/download/). Older versions can't open the new board.
- The program `dutchman-electronics`, version 0.5.0 or later. Step 3 shows how to check yours.

## 1. Get the program

1. Open the [releases page](https://github.com/dutchman-cad/dutchman-electronics/releases) and pick
   the newest version.
2. Download the file for your computer:

   | Your computer | The end of the file name |
   |---|---|
   | Windows | `x86_64-pc-windows-msvc.zip` |
   | Mac | `macos-universal.tar.gz` |
   | Linux on Intel or AMD | `x86_64-unknown-linux-gnu.tar.gz` |
   | Linux on ARM | `aarch64-unknown-linux-gnu.tar.gz` |

3. Unpack it. Inside is a folder with the program: `dutchman-electronics.exe` on Windows, and
   `dutchman-electronics` on a Mac or Linux.

[INSTALL.md](../../INSTALL.md) shows how to check that the download arrived whole.

## 2. Make a folder for the job

1. Make a new folder on your desktop and name it `convert`.
2. Copy the program into it.
3. Copy your board into it. If you have the Altium project file (`.PrjPcb`), copy that too. It holds
   the project's parameters and assembly variants.
4. Rename the copy of your board to `board.PcbDoc`, so that you can use the commands below as they
   are. Skip this when you copied the project file, because the project knows the board by its
   name. Type your board's own name in the commands instead.

A name with a space needs quotation marks in a command: `"my board.PcbDoc"`.

## 3. Open a terminal in that folder

**Windows**

1. Open the `convert` folder in File Explorer.
2. Click into the address bar at the top, type `powershell`, and press Enter. A window opens that
   already works in this folder.
3. Check the program:

   ```powershell
   .\dutchman-electronics.exe convert --help
   ```

**Mac**

1. Press Command and Space, type `terminal`, and press Enter.
2. Type `cd` and a space, drag the `convert` folder into the window, and press Enter.
3. Allow the program to run. We don't sign our downloads, so a Mac blocks them at first:

   ```sh
   xattr -d com.apple.quarantine ./dutchman-electronics
   ```

   If it says that there is no such attribute, nothing was blocked. Go on.
4. Check the program:

   ```sh
   ./dutchman-electronics convert --help
   ```

**Linux**

1. Open a terminal in the `convert` folder.
2. Allow the program to run, and check it:

   ```sh
   chmod +x ./dutchman-electronics
   ./dutchman-electronics convert --help
   ```

The answer must begin with `Converts a circuit board from one design program's file into another's.`
If it begins with something else, your version is too old for this guide.

## 4. Convert the board

Type this line and press Enter.

Windows:

```powershell
.\dutchman-electronics.exe convert board.PcbDoc --to kicad --out board.kicad_pcb --notes
```

Mac and Linux:

```sh
./dutchman-electronics convert board.PcbDoc --to kicad --out board.kicad_pcb --notes
```

First you see the report: what didn't come along, and what came along differently. The last lines
name the files that were made:

```text
wrote board.kicad_pcb
wrote board.kicad_pro
wrote board.kicad_pcb.notes.json
```

A board with 3D models has a line for each model file too. If you see no line that begins with
`wrote`, nothing was made. The last line then says why:

| It says | Do this |
|---|---|
| `already exists` or `already exist`, and `add --force` | Files from an earlier try are there. Add ` --force` to the end of the command to replace them. This also throws away changes that you made to them in KiCad. |
| `cannot read` and a file name | The name is typed wrong, or the board is in another folder. |
| `not a readable board file` | The file is damaged or not complete. Copy it again, or save it again in Altium. |
| `not a board file this module reads` | The file isn't a board we know. A schematic (`.SchDoc`) can't be converted. |

## 5. Open it in KiCad

1. Start KiCad.
2. Click **Open an existing project** in the toolbar on the left, and pick `board.kicad_pro` in the
   `convert` folder.
3. Double-click `board.kicad_pcb` in the list on the left.

The [KiCad manual](https://docs.kicad.org/10.0/en/kicad/kicad.html#using_the_kicad_project_manager)
shows this window.

These files belong together. When you move the board, move all of them:

| File | What it holds |
|---|---|
| `board.kicad_pcb` | The board |
| `board.kicad_pro` | Net classes, the smallest allowed sizes, and the project's parameters |
| `board.kicad_dru` | Rules for one net or one net class. It's there only when your board has such rules |
| `3dmodels` | A folder with the 3D models. It's there only when parts have a body |
| `board.board-data.json` | What the connectors, LEDs, buttons, and other controls do ([board data](../board-data.md)). KiCad doesn't need it. It's there only when your board has something to put in it |

There is no schematic. We convert the board only.

## 6. Where the report is

The report is in the terminal, above the lines that begin with `wrote`. The option `--notes` in the
command also put every note, in full, into `board.kicad_pcb.notes.json`. You can open that file with
any text editor. [Reading the report](reading-the-report.md) explains both.

## 7. Check the pours first

Every pour arrives with the copper that it had when the board was saved in Altium. From version 0.6.0
on, a solid pour becomes a **KiCad zone** when we can read its minimum width, clearance, and pad
connection. The board can have several clearance rules, for example for one net or net class, but we
must be able to read each one that comes before the pour's own (versions 0.6.0 and 0.6.1 still
need one clearance rule for all objects). For the pad connection, it needs one
polygon connection rule for all objects. All other pours become **fixed copper**, because a new fill
with a wrong setting could break a connection. The report says which setting is missing. To see
which one you have, click the copper: a zone has a clearance and a minimum width among its
properties.

If it is a zone:

- It adapts when you move a track and press B to fill all zones.
- A new fill can add copper. KiCad covers the tracks and vias of the zone's own net, and Altium can
  keep a gap there. The spokes at round pads can turn by 45 degrees. The report has a note for each
  such zone.
- Polygon pour cutouts become rule areas that keep zones out. In versions 0.6.0 and 0.6.1 they are
  missing, and a new fill covers them with copper. Convert such a board again with a later version.
- Look at the copper before you press B, and compare it afterward.

If it is fixed copper:

- Filling all zones in KiCad doesn't change this copper.
- When you add a track or a via, the copper doesn't move away from it. A new track of another net can
  touch the pour. Run KiCad's design rule check after every change; it reports such places.
- When you delete a track, the gap in the pour stays.
- To get a pour that adapts, draw a new KiCad zone on the same net, set its clearance and minimum
  width yourself, and delete the fixed copper there.

If the pours were out of date when the board was saved, they are out of date in KiCad too. In that
case, update them in Altium, save, and convert again.

Then go through [the ten checks](check-a-converted-board.md).

## What to do about the notes you'll see most

| The note is about | What happened | What to do |
|---|---|---|
| Pours or zones that become fixed copper | See step 7 | Nothing, unless you want to change the board there |
| Design rules that we cannot read, or that cover only some objects | KiCad doesn't check them. The note names the kinds | Set them again in KiCad, under File → Board Setup |
| A net class named Default | KiCad fills in its own values: clearance 0.2 mm and track width 0.2 mm | Type your own values under File → Board Setup → Net Classes |
| The smallest size measured on the board | Your board states no limit, so the project file holds the smallest size we found. It is not your designer's rule | Replace it with your board maker's limit |
| A font that is named but not included | Letters can look different, or take more or less room | Install that font on your computer |
| A text on copper that is left out | Other letters could touch other copper, so the text isn't there. The note gives its height and place | Type it again in KiCad, with a clear space around it |
| Texts in KiCad's own stroke font | Altium's line letters are drawn with KiCad's line letters | Look at texts that are close to pads |
| Keepouts | We don't know what each one keeps out, so there is none in the new board | Draw them again as rule areas |
| A square hole | KiCad has only round holes and slots. The hole is left out, with any copper around it | Add a round hole or a slot there |
| Dimensions | At most the number is drawn, without lines and arrows | Draw them again if you need them |
| Vias: filled, capped, plugged, or covered | The new file doesn't say it | Tell your board maker |
| A pad that belongs to no part | It sits in an added stand-in part | Don't count or order that part |
| A net with nothing on it | KiCad keeps a net only on its copper, so its name is gone | Nothing |

A last part of the report can say `In the source file itself:`. It names places where copper of two
nets already touches in your Altium file. Look at those in Altium.
