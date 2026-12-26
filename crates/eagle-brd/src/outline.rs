//! Completes a board edge that the Dimension lines of `<plain>` leave open with the Dimension
//! lines of placed packages. Evidence: docs/eagle/format-notes.md, "Board edge drawn in a part".
use super::{near, same_wire, Edge};
use board_model::Point;
use std::collections::{BTreeMap, BTreeSet};

/// The most lines of placed packages that we search.
pub(crate) const MAX_PART_EDGES: usize = 10_000;

/// A Dimension line of a placed package, in board coordinates.
pub(crate) struct PartEdge {
    pub edge: Edge,
    /// The element that places it, and its shape in that element's package.
    pub source: (usize, usize),
}

/// A closed loop made of `<plain>` lines and package lines.
pub(crate) struct Loop {
    pub edges: Vec<Edge>,
    /// The places of its `<plain>` lines in the list we were given.
    pub plain: Vec<usize>,
    pub parts: Vec<(usize, usize)>,
}

/// The points where lines end, each once: ends as close as [`near`] allows are one point.
#[derive(Default)]
struct Nodes {
    points: Vec<Point>,
    cells: BTreeMap<(i64, i64), Vec<usize>>,
}

impl Nodes {
    fn id(&mut self, p: Point) -> usize {
        // A cell as wide as the tolerance: a near point is in this cell or in one beside it.
        let cell = |v: f64| (v / 0.001).floor() as i64;
        let (x, y) = (cell(p.x), cell(p.y));
        for dx in -1..=1 {
            for dy in -1..=1 {
                let key = (x.saturating_add(dx), y.saturating_add(dy));
                let found = self.cells.get(&key).and_then(|ids| {
                    ids.iter()
                        .copied()
                        .find(|i| self.points.get(*i).is_some_and(|q| near(p, *q)))
                });
                if let Some(id) = found {
                    return id;
                }
            }
        }
        let id = self.points.len();
        self.points.push(p);
        self.cells.entry((x, y)).or_default().push(id);
        id
    }
}

struct Line<'a> {
    edge: &'a Edge,
    ends: [usize; 2],
    plain: Option<usize>,
    source: Option<(usize, usize)>,
}

/// The loops that the open `<plain>` lines make together with package lines. A line with a free
/// end takes no part; neither does a set of lines that meets itself, since we cannot tell which
/// way the edge runs there.
pub(crate) fn complete(plain: &[Edge], parts: &[PartEdge]) -> Vec<Loop> {
    let mut nodes = Nodes::default();
    let mut lines: Vec<Line<'_>> = Vec::new();
    // The lines between each pair of points, to read a line drawn twice once.
    let mut between: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    let plain = plain.iter().enumerate().map(|(i, e)| (e, Some(i), None));
    let parts = parts.iter().map(|p| (&p.edge, None, Some(p.source)));
    for (edge, plain, source) in plain.chain(parts) {
        let ends = [nodes.id(edge.a), nodes.id(edge.b)];
        let [a, b] = ends;
        if a == b {
            continue;
        }
        let same = between.entry((a.min(b), a.max(b))).or_default();
        if same
            .iter()
            .any(|i| lines.get(*i).is_some_and(|l| same_wire(l.edge, edge)))
        {
            continue;
        }
        same.push(lines.len());
        lines.push(Line {
            edge,
            ends,
            plain,
            source,
        });
    }
    let mut at = vec![BTreeSet::new(); nodes.points.len()];
    for (i, line) in lines.iter().enumerate() {
        for node in line.ends {
            if let Some(set) = at.get_mut(node) {
                set.insert(i);
            }
        }
    }
    // Take away lines with a free end until none is left.
    let mut free: Vec<usize> = (0..at.len()).collect();
    while let Some(node) = free.pop() {
        let Some(set) = at.get_mut(node).filter(|s| s.len() == 1) else {
            continue;
        };
        let Some(i) = set.pop_first() else {
            continue;
        };
        for other in lines.get(i).map_or([node; 2], |l| l.ends) {
            if let Some(set) = at.get_mut(other) {
                if set.remove(&i) {
                    free.push(other);
                }
            }
        }
    }
    let mut seen = vec![false; lines.len()];
    // A point's lines are gone through once, however many meet there.
    let mut gone = vec![false; at.len()];
    let mut loops = Vec::new();
    for start in 0..lines.len() {
        let kept = lines
            .get(start)
            .is_some_and(|l| at.get(l.ends[0]).is_some_and(|s| s.contains(&start)));
        if !kept || seen.get(start) != Some(&false) {
            continue;
        }
        // All lines joined to this one, and whether each of their ends joins just two.
        let mut joined = vec![start];
        let mut simple = true;
        if let Some(s) = seen.get_mut(start) {
            *s = true;
        }
        let mut next = 0;
        while let Some(&i) = joined.get(next) {
            next += 1;
            for node in lines.get(i).map_or([0; 2], |l| l.ends) {
                let (Some(set), Some(done)) = (at.get(node), gone.get_mut(node)) else {
                    continue;
                };
                if std::mem::replace(done, true) {
                    continue;
                }
                simple &= set.len() == 2;
                for &j in set {
                    if let Some(s) = seen.get_mut(j).filter(|s| !**s) {
                        *s = true;
                        joined.push(j);
                    }
                }
            }
        }
        if simple {
            loops.extend(walk(start, &lines, &at));
        }
    }
    loops
}

/// The loop through `start`, in order, when it takes lines from both `<plain>` and a package.
fn walk(start: usize, lines: &[Line<'_>], at: &[BTreeSet<usize>]) -> Option<Loop> {
    let mut found = Loop {
        edges: Vec::new(),
        plain: Vec::new(),
        parts: Vec::new(),
    };
    let first = lines.get(start)?.ends[0];
    let (mut i, mut node) = (start, first);
    // A loop is no longer than the list of lines.
    for _ in 0..lines.len() {
        let line = lines.get(i)?;
        let mut edge = line.edge.clone();
        let end = if line.ends[0] == node {
            line.ends[1]
        } else {
            std::mem::swap(&mut edge.a, &mut edge.b);
            edge.curve = -edge.curve;
            line.ends[0]
        };
        found.edges.push(edge);
        found.plain.extend(line.plain);
        found.parts.extend(line.source);
        node = end;
        if node == first {
            let both = !found.plain.is_empty() && !found.parts.is_empty();
            return both.then_some(found);
        }
        i = *at.get(node)?.iter().find(|j| **j != i)?;
    }
    None
}
