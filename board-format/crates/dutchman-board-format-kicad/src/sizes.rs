//! The smallest objects of a board, as we write them, for each size KiCad has a board minimum for.
//!
//! KiCad 10.0.9 rounds every length to a millionth of a millimeter before it compares, so we count
//! in those steps. Which object each minimum governs is measured in
//! `docs/neutral-format/kicad-writer.md`. The two distances to copper are in `distances.rs`.
use dutchman_board_core::{Refusal, WorkMeter};
use dutchman_board_model::{Bounds, BoxIndex, Point};

/// KiCad's steps in a millimeter.
const STEPS: f64 = 1e6;

/// A length in whole KiCad steps.
pub(super) fn steps(mm: f64) -> f64 {
    (mm * STEPS).round()
}

/// Whole KiCad steps in millimeters.
pub(super) fn millimeters(steps: f64) -> f64 {
    steps / STEPS
}

/// One of KiCad's board minimums.
pub(super) struct Minimum {
    pub key: &'static str,
    /// What KiCad 10.0.9 uses when the project file has no such key, in millimeters.
    pub default: f64,
    /// What it governs, in a note's words.
    pub what: &'static str,
}

pub(super) const TRACK_WIDTH: Minimum = Minimum {
    key: "min_track_width",
    default: 0.2,
    what: "track",
};
pub(super) const VIA_DIAMETER: Minimum = Minimum {
    key: "min_via_diameter",
    default: 0.5,
    what: "via",
};
pub(super) const HOLE_SIZE: Minimum = Minimum {
    key: "min_through_hole_diameter",
    default: 0.3,
    what: "hole",
};
pub(super) const RING: Minimum = Minimum {
    key: "min_via_annular_width",
    default: 0.1,
    what: "copper ring around a hole",
};
pub(super) const HOLE_TO_HOLE: Minimum = Minimum {
    key: "min_hole_to_hole",
    default: 0.25,
    what: "distance between two holes",
};
pub(super) const HOLE_CLEARANCE: Minimum = Minimum {
    key: "min_hole_clearance",
    default: 0.25,
    what: "distance from a hole to copper it is not joined with",
};
pub(super) const EDGE_CLEARANCE: Minimum = Minimum {
    key: "min_copper_edge_clearance",
    default: 0.5,
    what: "distance from copper to the edge of the board",
};

/// The smallest of the lengths it was given, in KiCad steps.
#[derive(Default)]
struct Least(Option<f64>);

impl Least {
    /// A length of zero or less is no size: KiCad would take such a minimum as no check at all.
    fn add(&mut self, steps: f64) {
        if steps > 0.0 && self.0.is_none_or(|least| steps < least) {
            self.0 = Some(steps);
        }
    }
}

/// A round hole, for the distance to other holes.
struct Hole {
    at: Point,
    diameter: f64,
    /// The copper layers it goes through, by their place in the stack.
    from: usize,
    to: usize,
    micro: bool,
}

/// The hole of a pad, or one that stands alone. It goes through the whole board.
pub(super) struct Bored {
    /// The size of the hole, or of a slot across.
    pub size: f64,
    pub round: bool,
    /// The narrowest copper around it, in KiCad steps, where we can tell.
    pub ring: Option<f64>,
}

/// A via as we write it.
pub(super) struct WrittenVia {
    pub at: Point,
    pub diameter: f64,
    pub drill: f64,
    /// The copper layers it joins, by their place in the stack.
    pub from: usize,
    pub to: usize,
    pub micro: bool,
}

/// The copper left on each side of a hole, in KiCad steps: half of what the hole does not take.
pub(super) fn ring(copper: f64, hole: f64) -> f64 {
    ((steps(copper) - steps(hole)) / 2.0).floor()
}

/// What the writer has written so far.
#[derive(Default)]
pub(super) struct Sizes {
    track: Least,
    via: Least,
    hole: Least,
    ring: Least,
    holes: Vec<Hole>,
}

impl Sizes {
    pub fn track(&mut self, width: f64) {
        self.track.add(steps(width));
    }

    /// Microvias have minimums of their own in KiCad, except for the ring.
    pub fn via(&mut self, via: &WrittenVia) {
        self.ring.add(ring(via.diameter, via.drill));
        if !via.micro {
            self.via.add(steps(via.diameter));
            self.hole.add(steps(via.drill));
        }
        self.holes.push(Hole {
            at: via.at,
            diameter: via.drill,
            from: via.from,
            to: via.to,
            micro: via.micro,
        });
    }

    /// The copper of a via on one layer, where it is smaller than the via. KiCad compares it
    /// with the minimum for via diameters.
    pub fn narrow_via(&mut self, diameter: f64) {
        self.via.add(diameter);
    }

    pub fn bored(&mut self, at: Point, bored: &Bored) {
        self.hole.add(steps(bored.size));
        if let Some(ring) = bored.ring {
            self.ring.add(ring);
        }
        // KiCad does not compare slots.
        if bored.round {
            self.holes.push(Hole {
                at,
                diameter: bored.size,
                from: 0,
                to: usize::MAX,
                micro: false,
            });
        }
    }

    /// Each board minimum with the smallest size it governs, in KiCad steps. `None` when the board
    /// has nothing of the kind, or holes no closer than KiCad asks for by default.
    pub fn smallest(
        &self,
        meter: &mut WorkMeter,
    ) -> Result<[(&'static Minimum, Option<f64>); 5], Refusal> {
        Ok([
            (&TRACK_WIDTH, self.track.0),
            (&VIA_DIAMETER, self.via.0),
            (&HOLE_SIZE, self.hole.0),
            (&RING, self.ring.0),
            (&HOLE_TO_HOLE, self.closest(meter)?.0),
        ])
    }

    /// The least distance between the edges of two holes that share a layer, among those closer
    /// than KiCad's default. Holes that touch have none: KiCad reports them whatever the minimum.
    fn closest(&self, meter: &mut WorkMeter) -> Result<Least, Refusal> {
        let around = |hole: &Hole| Bounds::around([hole.at]).grown(hole.diameter / 2.0);
        let index = BoxIndex::new(self.holes.iter().map(around));
        let mut least = Least::default();
        for (i, hole) in self.holes.iter().enumerate() {
            let place = around(hole).grown(HOLE_TO_HOLE.default);
            // Each pair once.
            for other in index.near(&place, meter)?.into_iter().filter(|j| *j > i) {
                let Some(other) = self.holes.get(other) else {
                    continue;
                };
                let meet = hole.from <= other.to && other.from <= hole.to;
                if !meet || (hole.micro && other.micro) {
                    continue;
                }
                let centers = (hole.at.x - other.at.x).hypot(hole.at.y - other.at.y);
                let apart = steps(centers - hole.diameter / 2.0 - other.diameter / 2.0);
                if apart < steps(HOLE_TO_HOLE.default) {
                    least.add(apart);
                }
            }
        }
        Ok(least)
    }
}
