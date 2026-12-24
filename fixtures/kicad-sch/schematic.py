"""Writes small KiCad schematics (.kicad_sch) for the tests of crates/kicad-sch.

Our own code, after the published pages of the format:
https://dev-docs.kicad.org/en/file-formats/sexpr-schematic/ and
https://dev-docs.kicad.org/en/file-formats/sexpr-intro/. Coordinates are in units of 1.27 mm.
Released under CC0 1.0 with the schematics it makes.
"""

GRID = 1.27
FONT = "(effects (font (size 1.27 1.27)))"
STROKE = "(stroke (width 0) (type default))"


def mm(v):
    return f"{round(v * GRID, 4):g}"


def quoted(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def pin(number, name, x, y, turn=0, kind="passive", hide=False, more=""):
    """A library pin; x and y are its connection point, Y up as in a symbol library."""
    hidden = "(hide yes) " if hide else ""
    return (
        f"(pin {kind} line (at {mm(x)} {mm(y)} {turn}) (length 1.27) {hidden}"
        f"(name {quoted(name)} {FONT}) (number {quoted(number)} {FONT}){more})"
    )


def prop(key, value, x=0, y=0, hide=False):
    hidden = " (hide yes)" if hide else ""
    return f"(property {quoted(key)} {quoted(value)} (at {mm(x)} {mm(y)} 0){hidden} {FONT})"


class Symbol:
    """A library symbol: units is {(unit, style): [pins]}."""

    def __init__(self, lib_id, prefix, units, power="", extends=None, fields=(), more=""):
        self.lib_id, self.prefix, self.units = lib_id, prefix, units
        self.power, self.extends, self.fields, self.more = power, extends, list(fields), more

    def text(self):
        name = self.lib_id.split(":")[-1]
        out = [f"(symbol {quoted(self.lib_id)}"]
        if self.extends:
            out.append(f"(extends {quoted(self.extends)})")
        if self.power:
            out.append(self.power)
        out.append("(exclude_from_sim no) (in_bom yes) (on_board yes)")
        if self.more:
            out.append(self.more)
        given = dict(self.fields)
        for key, value in [("Reference", self.prefix), ("Value", name), ("Footprint", ""),
                           ("Datasheet", ""), ("Description", "")]:
            out.append(prop(key, given.pop(key, value), hide=key not in ("Reference", "Value")))
        out += [prop(k, v, hide=True) for k, v in given.items()]
        for (unit, style), pins in self.units.items():
            out.append(f"(symbol {quoted(f'{name}_{unit}_{style}')} " + "\n".join(pins) + ")")
        return "\n".join(out) + ")"


def resistor(lib_id="test:R", names=("", "")):
    return Symbol(lib_id, "R", {(1, 1): [pin("1", names[0], 0, 3, 270),
                                         pin("2", names[1], 0, -3, 90)]})


def power(name, scope="(power global)", number="1", pin_name=""):
    return Symbol(f"test:{name}", "#PWR", {(1, 1): [pin(number, pin_name, 0, 0, 90, "power_in")]},
                  power=scope)


class Sheet:
    """One schematic file."""

    count = 0

    def __init__(self, project, name, uuid=None):
        self.project, self.name = project, name
        Sheet.count += 1
        self.series = Sheet.count
        self.next = 0
        self.uuid = uuid or self.new_uuid()
        self.libs, self.items, self.root = {}, [], False

    def new_uuid(self):
        self.next += 1
        return f"{self.series:08x}-0000-4000-8000-{self.next:012x}"

    def add(self, text):
        self.items.append(text)

    def wire(self, *points, token="wire"):
        for (x1, y1), (x2, y2) in zip(points, points[1:]):
            self.add(f"({token} (pts (xy {mm(x1)} {mm(y1)}) (xy {mm(x2)} {mm(y2)})) {STROKE} "
                     f"(uuid {quoted(self.new_uuid())}))")

    def bus(self, *points):
        self.wire(*points, token="bus")

    def bus_entry(self, x, y, dx=2, dy=2):
        self.add(f"(bus_entry (at {mm(x)} {mm(y)}) (size {mm(dx)} {mm(dy)}) {STROKE} "
                 f"(uuid {quoted(self.new_uuid())}))")

    def junction(self, x, y):
        self.add(f"(junction (at {mm(x)} {mm(y)}) (diameter 0) (color 0 0 0 0) "
                 f"(uuid {quoted(self.new_uuid())}))")

    def no_connect(self, x, y):
        self.add(f"(no_connect (at {mm(x)} {mm(y)}) (uuid {quoted(self.new_uuid())}))")

    def label(self, text, x, y, kind="label", shape="input", turn=0):
        look = "" if kind in ("label", "text") else f"(shape {shape}) "
        self.add(f"({kind} {quoted(text)} {look}(at {mm(x)} {mm(y)} {turn}) {FONT} "
                 f"(uuid {quoted(self.new_uuid())}))")

    def place(self, lib, ref, x, y, turn=0, mirror="", unit=1, style=1, value=None, fields=(),
              paths=None, flags="(exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no)",
              more=""):
        """Places a symbol. paths: {instance path: (reference, unit)}; None is the root sheet."""
        self.libs[lib.lib_id] = lib
        given = dict(fields)
        texts = []
        for key, start in [("Reference", ref), ("Value", value or lib.lib_id.split(":")[-1]),
                           ("Footprint", ""), ("Datasheet", ""), ("Description", "")]:
            texts.append(prop(key, given.pop(key, start), x + 2, y,
                              hide=key not in ("Reference", "Value")))
        texts += [prop(k, v, x, y, hide=True) for k, v in given.items()]
        if paths is None:
            paths = {f"/{self.uuid}": (ref, unit)}
        where = "".join(f"(path {quoted(p)} (reference {quoted(r)}) (unit {u}))"
                        for p, (r, u) in paths.items())
        flip = f"(mirror {mirror}) " if mirror else ""
        self.add(f"(symbol (lib_id {quoted(lib.lib_id)}) (at {mm(x)} {mm(y)} {turn}) {flip}"
                 f"(unit {unit}) (body_style {style}) {flags} (uuid {quoted(self.new_uuid())}) "
                 + "\n".join(texts)
                 + f"{more} (instances (project {quoted(self.project)} {where})))")

    def sheet(self, name, file, x, y, pins=(), uuid=None, paths=None, w=20, h=20, more=""):
        """A sheet symbol; pins: (name, shape, x, y). Returns its uuid."""
        uuid = uuid or self.new_uuid()
        if paths is None:
            paths = {f"/{self.uuid}": "2"}
        where = "".join(f"(path {quoted(p)} (page {quoted(n)}))" for p, n in paths.items())
        ports = "\n".join(
            f"(pin {quoted(n)} {shape} (at {mm(px)} {mm(py)} {180 if px == x else 0}) "
            f"(uuid {quoted(self.new_uuid())}) {FONT})" for n, shape, px, py in pins)
        self.add(f"(sheet (at {mm(x)} {mm(y)}) (size {mm(w)} {mm(h)}) {more} {STROKE} "
                 f"(fill (color 0 0 0 0)) (uuid {quoted(uuid)}) {prop('Sheetname', name, x, y)} "
                 f"{prop('Sheetfile', file, x, y)} {ports} "
                 f"(instances (project {quoted(self.project)} {where})))")
        return uuid

    def text(self):
        libs = "\n".join(s.text() for s in self.libs.values())
        tail = '(sheet_instances (path "/" (page "1")))' if self.root else ""
        return (f'(kicad_sch (version 20260306) (generator "dutchman_test") '
                f'(generator_version "10.0") (uuid {quoted(self.uuid)}) (paper "A3")\n'
                f"(lib_symbols {libs})\n" + "\n".join(self.items) + f"\n{tail})\n")

    def write(self, folder):
        (folder / f"{self.name}.kicad_sch").write_text(self.text(), encoding="utf-8")
