# Bundled desktop UI fonts

The app-owned local settings and fallback use the exact **Google Sans v77 Latin
variable WOFF2** already vendored by the Pidailey Workflow website at
`f807ab28235b03962339281937a0498634525c11`,
`portal/worker/google-sans.js` (blob `8e1c4b6c2d4db2599ea92b1aefba622714f81ebb`).
The remote Workflow and Console views retain their own existing font subsets;
the local panels use English fixed labels and need only the Latin subset.

Source: [Google Sans](https://github.com/googlefonts/googlesans),
[official Google Fonts CSS](https://fonts.googleapis.com/css2?family=Google+Sans:wght@400..700&display=swap).
The original WOFF2 is unmodified; SHA-256:
`70ed13275972448c0ae41790dd989c8dda3d04b704bac9608d77de2f60b11117`.

The Windows app-drawn caption text uses the regular weight (400) instantiated
from the same Latin WOFF2 as a TrueType face, with a distinct private family
name **Pidailey UI Sans** to avoid binding to a different installed system font.
Glyph metrics and outlines for every caption character match the original
default-weight source. SHA-256 of the derived TTF:
`e8c9d9fcb57789ddbd4e29f7078c73ba0e18eda41f5a2194ec0ee7b6c9ceef8e`.
The included [SIL OFL 1.1 license](OFL.txt) covers both fonts; Google is not
affiliated with or endorsing Pidailey.

The native font is registered only in the app process using
`AddFontMemResourceEx`, with removal on native window cleanup. If registration
fails, use Segoe UI. System window controls, menus and native dialogues retain
their platform fonts. Local HTML loads only bundled font bytes, with no remote
font fetch or new runtime dependency. The idle and splash pages need no font.
