# Feature attribute audit

We audited every `@n` name and per-record `;n=v` list in
`crates/odbpp/tests` at origin/main
`df124727a15e886380529041f8b7a4b6fab78c48`. We used only our CC0 exports,
their paired KiCad board files, and the existing reader. We did not use the
ODB++ specification. Counts below are attribute occurrences in feature and
component files, flags included, rather than unique physical objects.

| Name | Occurrences | Behavior before this change | Behavior after this change |
| --- | ---: | --- | --- |
| `.smd` | 36 | Read for pad classification by the shared shape parser | Preserved |
| `.pad_usage` | 109 | Read for part/via pad classification by the shared shape parser | Preserved; other contexts receive counted notes |
| `.string` | 311 | Read for silkscreen labels; fabrication strokes receive generic unread-feature notes | Silkscreen preserved; other contexts receive attribute counts |
| `.drill` | 23 | Silently dropped, including protection layers | Counted in dropped notes |
| `.geometry` | 83 | Silently dropped | Counted in dropped notes |
| `.comp_mount_type` | 7 | Silently dropped from component records | Counted in dropped notes |

We found no `.plated_type`, `.via_type`, `.net`, or `.comp` attribute names
in these exports. Nets and pad ownership already come from `eda/data`;
drill layers and matched copper pads already establish holes and vias.
We preserve those model fields. The neutral model has no field for the
additional geometry label, drill classification label, or mounting type.
For example, the through-hole export uses `.drill=0` for its two plated
component drills and `.drill=1` for its bare unplated hole, while the
track/arc/via export uses `.drill=2` and `.geometry` referring to
`VIA_ROUNDD800000`. We count these labels without inferring a general
value vocabulary beyond the paired exports.

We report unused attribute occurrences per layer and file, even when a
separate note already counts unread geometry. Unknown attribute names or
indices also receive counts. Unused table declarations alone are dictionaries,
not discarded feature values.

Since that audit, `.drill` on a drill layer tells the kind of a hit, and `.no_pop` on a part says
that it is not placed ([format notes](format-notes.md)). Neither is counted there any more.
