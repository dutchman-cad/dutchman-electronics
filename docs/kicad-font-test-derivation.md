# Font expectation derivation

We preserve a named unembedded face as TrueType metadata so drawing can resolve
it locally. The hand-written input explicitly says `(face "Test Sans")` and
sets neither bold nor italic, so the new model expectation is family Test Sans,
bold false, italic false. It has no embedded file. The reader therefore makes
no claim that local lookup failed; the drawing layer owns that note.

The hostile embedded-font tests use the same face declaration. Invalid bytes
still produce their existing warning, but the requested family survives for
local lookup. These are changes to metadata expectations, not inferred glyph
measurements. We keep this derivation with the expectation changes for a
separate commit.
