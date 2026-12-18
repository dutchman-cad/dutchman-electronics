# GenCAD sources

We plan a reader for GenCAD, an ASCII board-exchange format that many layout tools can write. This page records which descriptions and files we may learn from. See the [reader plan](plan.md) and the [test-board plan](test-boards.md).

## Verification status: December 17, 2026

We searched the web and the public code-hosting site on December 17, 2026.

### Specification

- **We found no published GenCAD 1.4 specification that we can use.** The format is usually described as GenCAD 1.4 (the files we looked at say `GENCAD 1.4` on their second line), and its description has been passed around by tool vendors. The pages that were reachable from here gave us no document, and the vendor page we tried (`artwork.com/gencad/`) did not answer. We did not find a copy that states terms allowing use.
- A copy of unknown origin, or one with no stated terms, is not "public vendor documentation with no restriction on use" (LEGAL.md). So **we plan to learn the format from test files only**: files we export from our own CC0 boards, and openly licensed files listed below, observed byte by byte and compared in pairs that differ by one thing.
- If someone later finds a specification whose terms allow use, the plan changes in one place: add its URL, date, revision, SHA-256, and terms here before any reader step relies on it.

| Candidate description | Publisher | Terms as found | Decision under LEGAL.md |
|---|---|---|---|
| GenCAD 1.4 specification | Not found at a publisher we could reach | None found | Not used. |

### Code we never read

We never read the source of any GenCAD reader or writer, in any tool or viewer, including KiCad's exporter (GPL). We never fetch from `gitlab.com/kicad/code` or its mirrors. KiCad is used only as a program, to write files from our own boards. Repositories on the list below are used for their `.cad` data files only.

## Openly licensed published `.cad` files

Found by searching public repositories for files that start with a GenCAD header. We keep a file only when its repository states a license that CONTRIBUTING.md accepts for third-party boards (CC0 1.0, CC BY 4.0, CC BY-SA 4.0, or a permissive license). We do not commit them; a later step downloads them pinned by commit and SHA-256, as `fixtures/eagle/fetch.sh` does.

| File | Repository | License (as stated) | Commit | SHA-256 | Writer named in header |
|---|---|---|---|---|---|
| `hardware/evend-adapter/kicad/evend-adapter/evend-adapter.cad` | `temoto/vender` | CC0 1.0 (the repository's `LICENSE`) | `225a5e4f4a4734052af75b8ac3f4a3ed614baaf4` | `a164be61952fc48032436c77143b91e6571dbed63577121ddf25fb1f7fc6a239` | KiCad 5.1.2 |
| `schematics/m5-pantilt/m5-pantilt.cad` | `stack-chan/stack-chan` | Apache-2.0 (the repository's README and `LICENSE`) | `e13e70d4e1abaf0ac4c3709ec4703b4cf0b3e823` | `eeead6b669eb25ad0a2dd00d67d85576a9e83808ad1fa46d0d5a4c288f983a76` | KiCad 5.1.5 |

Raw URL form: `https://raw.githubusercontent.com/<repository>/<commit>/<path>`. Both files are about 21 KB and 40 KB. Apache-2.0 needs attribution and the license notice kept; the `stack-chan` file needs an `ATTRIBUTION.md` line when a step uses it.

Not accepted: files from repositories with GPL, AGPL, or no stated license, and any with a non-commercial term (for example OpenHornet's), because CONTRIBUTING.md does not accept those for boards.

### What these two files already show

Both come from one writer, so they show that writer's habits and nothing else. Other tools write other options; that is why [test-boards.md](test-boards.md) asks for several exports with the settings recorded.

- Section names seen: `$HEADER`, `$BOARD`, `$PADS`, `$PADSTACKS`, `$ARTWORKS`, `$DEVICES`, `$SHAPES`, `$COMPONENTS`, `$SIGNALS`, `$TRACKS`, `$ROUTES`, each closed by its `$END…` line.
- The `evend-adapter` file has an empty `$BOARD` section (no outline), so a reader must not assume an outline exists.
- Header lines seen: `GENCAD 1.4`, `USER`, `DRAWING`, `REVISION`, `UNITS INCH`, `ORIGIN 0 0`, `INTERTRACK 0`.
