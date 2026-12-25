//! `$BOARD`: the outline of the board and its cutouts.
use crate::{
    geometry::{self, area, chain, contains, ends},
    header::Header,
    text::{Line, Tally},
    Budget,
};
use board_model::{Contour, Outline, ReadError, Segment, Severity};

#[derive(Default)]
pub(crate) struct Drawing {
    pieces: Vec<Segment>,
}

/// One `LINE` or `ARC` record of a drawing. `None` for a piece that draws nothing or that we
/// cannot use, which is counted. `on_board` says whether `ORIGIN` moves it.
pub(crate) fn piece(
    header: &Header,
    line: &Line,
    on_board: bool,
    tally: &mut Tally,
) -> Result<Option<Segment>, ReadError> {
    let point = |i: usize| {
        if on_board {
            header.place(line, i)
        } else {
            header.local(line, i)
        }
    };
    let is_arc = line.keyword() == "ARC";
    let drawn = if is_arc {
        geometry::arc(point(0)?, point(2)?, point(4)?)
    } else {
        geometry::line(point(0)?, point(2)?)
    };
    if drawn.is_none() {
        let what = if is_arc {
            "arc(s) whose ends do not lie on one circle omitted"
        } else {
            "line(s) with no length omitted"
        };
        tally.add(Severity::Dropped, what, 1);
    }
    Ok(drawn)
}

impl Drawing {
    pub(crate) fn record(
        &mut self,
        header: &Header,
        line: &Line,
        tally: &mut Tally,
    ) -> Result<(), ReadError> {
        match line.keyword() {
            "LINE" | "ARC" => {
                if let Some(s) = piece(header, line, true, tally)? {
                    geometry::push(&mut self.pieces, s)?;
                }
            }
            other => tally.unread(other, "BOARD"),
        }
        Ok(())
    }

    /// The largest contour is the board, and those inside it are its cutouts.
    pub(crate) fn finish(self, work: &mut Budget, tally: &mut Tally) -> Result<Outline, ReadError> {
        if self.pieces.is_empty() {
            tally.add(
                Severity::Warning,
                "board(s) with nothing in the $BOARD section: the outline is omitted",
                1,
            );
            return Ok(Outline::default());
        }
        let (mut contours, open) = chain(self.pieces, work)?;
        tally.add(
            Severity::Dropped,
            "outline piece(s) that close no contour omitted",
            open,
        );
        let largest = contours
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| area(a).abs().total_cmp(&area(b).abs()))
            .map(|(i, _)| i);
        let Some(largest) = largest else {
            return Ok(Outline::default());
        };
        let mut outer = contours.swap_remove(largest);
        geometry::turn(&mut outer, true);
        let mut cutouts = Vec::new();
        let mut outside = 0usize;
        for mut contour in contours {
            work.spend(outer.segments.len())?;
            if middle(&contour).is_some_and(|p| contains(&outer, p)) {
                geometry::turn(&mut contour, false);
                cutouts.push(contour);
            } else {
                outside = outside.saturating_add(1);
            }
        }
        tally.add(
            Severity::Dropped,
            "outline contour(s) outside the largest one omitted: we read one board",
            outside,
        );
        Ok(Outline { outer, cutouts })
    }
}

/// The middle of the first piece's chord: a corner may lie on the edge of the contour around it.
fn middle(c: &Contour) -> Option<board_model::Point> {
    let (a, b) = ends(c.segments.first()?);
    Some(board_model::Point {
        x: (a.x + b.x) / 2.0,
        y: (a.y + b.y) / 2.0,
    })
}
