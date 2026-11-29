Newstroke — Vladimir Uryvaev (vovanium), CC0

We bundle the author's glyph libraries and Unicode list from:
http://vovanium.ru/_media/sledy/newstroke/newstroke-font.tgz
See SOURCE.txt for the archive SHA-256 and the author's CC0 statement.
AUTHOR-README.txt is the unchanged upstream README. SHA256SUMS records the
original data hashes (its README.txt entry refers to AUTHOR-README.txt here).

We wrote our own bounded Rust reader of the P polylines and X spacing/attachment
pins. No upstream converter or generated C/C++ is included or used.
We interpret ! as horizontal reflection: PAREN and !PAREN form ( and ).
Overlays use a common origin; NAME=NAME joins attachment pins. Unsupported
operators produce a counted missing glyph. The supplied Unicode list predates
kana.lib; a small explicit katakana map supplements its unambiguous names.

The author's statement: "Now released under CC0 licence, to give it right to be
used in any project." https://creativecommons.org/publicdomain/zero/1.0/
We credit the author voluntarily; CC0 requires no attribution.
