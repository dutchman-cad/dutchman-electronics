# Standard component appearance

We use typical dimensions for standard replacement bodies. They describe a family,
not a particular product, and do not replace a supplied model.

We draw a keyed black shroud around a 2x5 surface-mount header on a 1.27 mm grid
only when its footprint name or value says `shrouded`, `box header`, `IDC`, or
`FTSH` with a `-K` option. The typical enclosure is 9.0 by 5.0 by 5.0 mm, with
a 2.0 mm slot in one long wall. Metal pins meet the pads through flat tails.
We retain the plain header for names and values that do not identify a shroud;
`SWD` alone does not identify one. The slot is on the side of pad 1, as usual for
these headers; when no pad, or more than one, has the number 1, the slot's side
is a guess.

We add a minus mark to an electrolytic can only when its polarized footprint
(`CP`, `CPOL`, or `polarized` as a word) and numbered pad 1 establish the plus
side. We place the mark toward the other pad in the component's own frame, so it
follows rotation and a flip to the bottom side. We leave the existing can
unchanged when polarity is unknown; a capacitor designator or a can name alone
does not establish polarity.

We draw the surface-mount mark as a black circular segment on the aluminum top,
0.01 mm thick and one quarter of the diameter deep. For a through-hole can, we
draw a light stripe on a 60 degree sector of the curved sleeve, 0.01 mm thick.
These are typical markings, not product identification or assembly instructions.

We use pale gold `#d6bd78` for ENIG pads, the default bare-pad finish, plated
holes that take this finish, and gold component leads. Other finish colors and
all geometry stay the same.
