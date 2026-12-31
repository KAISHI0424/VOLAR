# Non-ASCII text in AVL's input files

AVL reads its files byte by byte, and every length in it (a line, a name,
the part of a line it reads numbers from) counts bytes. VOLAR reads text as
characters, so for text that is not plain ASCII it counts the bytes AVL
would see, cuts where AVL cuts, and says so when the two can't agree. This
page explains how, with the exact warning texts. Every rule was checked by
running scenario files through the reference AVL 3.52; the folders are
listed at the end.

## Which encoding

VOLAR reads a file (`.avl`, `.mass`, an `AFILE` airfoil file or a `BFILE`
body file) as **UTF-8** when its bytes are valid UTF-8. Otherwise it reads
it as **Latin-1** (ISO 8859-1): one character per byte, so every byte AVL
sees is one character to VOLAR and every limit cuts exactly where AVL's
does. `volar check` prints a note for an `.avl` file read this way:

- `read as Latin-1: the file is not UTF-8`

The files that only VOLAR reads, a `.polars` side file and the polar tables it
names, are read the same way (T3850), so the side file may have another
encoding than its model: the surfaces are found by their letters. A UTF-8 byte
order mark, as Excel's "CSV UTF-8" writes, counts for nothing there. Two kinds
of files are refused:

- `the file is UTF-16 text: save it as UTF-8`
- `the file is not text`

AVL prints names and units byte for byte, so a Latin-1 file's text comes
out of AVL as Latin-1 bytes. VOLAR prints it the same way: `volar check`
writes the file's text in its warnings and errors (names, quoted lines) as
the file's own Latin-1 bytes, and `volar mass` its summary; the file name
you typed, and VOLAR's own words, stay UTF-8 (T236). The `--json` output is
always UTF-8.

AVL's listings pad and cut names and titles to a number of bytes, so the
same name is followed by another number of blanks in a Latin-1 file than in
a UTF-8 one (T3167). The listings of `volar solve`, `volar derivs`,
`volar hinge` and `volar shear`, and every text and file of `volar replay`,
have the blanks AVL's have. The files the commands write in AVL's formats
(`--mrf`, `--eig`, `--system`, and `--output` of `volar pressures --format
avl`) hold AVL's bytes, Latin-1 for a Latin-1 file, while what goes to the
terminal, and any other file, is UTF-8 (T3191). `volar replay` holds every text
as bytes, as AVL does: the keystrokes, the names of the model, its run cases and
its units keep their own in the listings and saved files, whatever encodings meet
in a session (T3845), and the files the keystrokes name are the typed ones
(T3200). Checked on `tests/data/accents/`: one model in both
encodings, with every listing AVL prints or writes.

## AVL's byte limits

| File | What | AVL keeps |
|---|---|---|
| `.avl` | a line (`RDLINE`, `CHARACTER*256`) | 256 bytes |
| `.avl` | numbers read from a line (`GETFLT`) | 128 bytes; after a `CONTROL` or `DESIGN` name, bytes up to 120 |
| `.avl` | the title | 80 bytes |
| `.avl` | surface and body names | 40 bytes |
| `.avl` | control and design variable names | 16 bytes |
| `.mass` | a line (`MASGET`, `CHARACTER*256`) | 256 bytes |
| `.mass` | a table row (`GETFLT`) | 128 bytes |
| `.mass` | a `*` or `+` line | bytes 2 to 80 |
| `.mass` | a unit name (`Lunit`, `Munit`, `Tunit`, `g`, `rho`) | 32 bytes |
| `AFILE`, `BFILE` | the name line and the grid-domain line (`READBL`) | 80 bytes |

In UTF-8 text a character takes 1 to 4 bytes, so a name of 20 characters
can be cut by a 32-byte limit, and a line of 200 characters by a 256-byte
one. VOLAR counts the UTF-8 bytes; in Latin-1 text each character is one
byte.

AVL builds derived unit names (the force, inertia and other units, such as
`kg-m^2`) in 32 bytes too. VOLAR keeps them whole in `derived_units`, and
its mass summary prints the inertia unit cut at 32 bytes, as AVL prints it
(T290). So are the units of OPER's `M` menu and of a saved run case file
(T1550). After a mass unit name cut inside a character, AVL's derived names
also hold that character's first bytes. `volar replay` prints them, and those of
a title or name that AVL cuts so (T3209). Every other command leaves the cut
character out.

Control and design names are matched on bytes, as AVL matches them
(VOLAR keeps each name's bytes as written for that).

## A limit inside a character

When a limit falls inside a UTF-8 character, AVL keeps the character's
first bytes. They are not text: AVL prints them as they are, and they are
not a number. VOLAR can't keep part of a character, so:

- **In a title, a name or a unit name** VOLAR drops the character and warns.
  In an `.avl` title or name, blanks before the dropped character are
  trimmed with it. In a `.mass` unit name and a coordinate file's name
  they stay, as AVL keeps them (its trimming stops at the partial bytes).
- **Where AVL reads numbers** VOLAR keeps the character whole. It is not a
  number either, so the line is read (or refused) as AVL reads it: a bad
  `.mass` row or `*` line is skipped, a coordinate file's domain line is a
  read error, and a character beyond the numbers a line needs is never
  read.
- **At the end of an `.avl` line** (byte 256) VOLAR drops the character and
  warns. It lies past the numbers AVL reads, which end by byte 128.
- **On a coordinate file's first line** a split character counts as a
  name character, as AVL's partial bytes do: the line is a name.

## The warnings

Each example below is what VOLAR gives for one of the scenario files.

A title or name longer than AVL keeps (the same for the title, a surface,
body, control or design variable name, with its own limit):

- `the surface name is longer than 40 bytes; AVL keeps only 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaé'`

The same when the cut falls inside a character:

- `the control name is longer than 16 bytes; AVL cuts it inside 'é' (keeping 1 of its 2 UTF-8 bytes, which are not text); VOLAR drops that character and keeps 'aaaaaaaaaaaaaaa'`
- `the title is longer than 80 bytes; AVL cuts it inside '😀' (keeping 3 of its 4 UTF-8 bytes, which are not text); VOLAR drops that character and keeps 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'`

An `.avl` line whose 256-byte cut falls inside a character:

- `the line is longer than 256 bytes; AVL cuts it inside 'é' (keeping 1 of its 2 UTF-8 bytes, which are not text); VOLAR drops that character`

A `.mass` unit name whose 32-byte cut falls inside a character:

- `the unit name is longer than 32 bytes; AVL cuts it inside 'é' (keeping 1 of its 2 UTF-8 bytes, which are not text); VOLAR drops that character`

A `.mass` parameter line whose 256-byte cut falls inside a character of
the unit name, or of the number (then the line is skipped, as AVL skips
it):

- `the line is longer than 256 bytes; AVL cuts it inside 'é' (keeping 1 of its 2 UTF-8 bytes, which are not text); VOLAR drops that character`
- `bad data line ignored: expected a number after '=', found '1.0' and part of 'é' (AVL reads 256 bytes of the line)`

A coordinate file's name line whose 80-byte cut falls inside a character:

- `the name line is longer than 80 bytes; AVL cuts it inside 'é' (keeping 1 of its 2 UTF-8 bytes, which are not text); VOLAR drops that character`

A bad `.mass` row whose 128-byte cut falls inside a character shows
U+FFFD (`�`) for AVL's partial bytes in its "bad data line ignored"
message.

### Retired

Before VOLAR counted bytes it gave one general warning at the first
non-ASCII line of a UTF-8 file, saying that its column limits could cut
differently from AVL's. It is gone: for `.avl` files since T278, `.mass`
files since T287 and coordinate files since T288.

## Scenario files

Most in `tests/data/avl-quirks/`, each with its AVL log (`<folder>.txt`)
where it has one:

- `tests/data/avl-quirks/latin1/`: `.avl` files that are not UTF-8 (T196).
- `tests/data/avl-quirks/latin1-mass/`: Latin-1 and UTF-8 `.mass` and
  coordinate files (T226).
- `tests/data/avl-quirks/utf8-names/`: titles and names cut at 80, 40 and
  16 bytes, inside 2, 3 and 4-byte characters (T274; probe `names_input`).
- `tests/data/avl-quirks/utf8-lines/`: `.avl` lines cut at 256 bytes and
  numbers read up to byte 120 (T278).
- `tests/data/avl-quirks/utf8-mass/`: `.mass` files cut at 256, 128, 80
  and 32 bytes (T287).
- `tests/data/accents/`: every OPER and MODE listing of a model with
  accented names, as Latin-1 and as UTF-8 (T3167), and a UTF-8 session on
  the Latin-1 one (T3192), and sessions whose first Latin-1 file comes after
  names typed in UTF-8 (T3203) or after a model with UTF-8 names (T3208), or is
  its run case file (T3845).
- `tests/data/cut-names/`: a model, its run case and AVL's listings, with every
  kind of name cut inside a character (T3209).
- Coordinate files: the UTF-8 files of the `readbl` probe input,
  `tools/probes/data/coord_files.txt` (T288).

## `.run` files (T233)

`.run` files are read the same way: text that is not UTF-8 is read as
Latin-1, and `RUNGET`'s cuts (80 bytes per line, 40 per run-case title, 12
per variable or constraint name, 8 per parameter name) and name matches are
on the file's own bytes, so they fall where AVL's fall. A `.run` name matches
a control only when its bytes equal the `.avl` file's (a UTF-8 `.avl` and a
Latin-1 `.run` do not match, as in AVL). VOLAR says so at the first such line
(T3846), after AVL's own `Ignoring unrecognized variable: Klöppe`:

- `this file is saved as Latin-1 text and the .avl file as UTF-8, so 'Klöppe' has other bytes in the two and AVL ignores its lines: save both as UTF-8`

In VS Code the mark's quick fix saves the Latin-1 one of the two as UTF-8 (T3847).

Where a cut splits a UTF-8
character, AVL keeps its first bytes; VOLAR drops them. Checked against the
reference AVL on `tests/data/run-bytes/` (`run.sh`, `tests/data/run-bytes.txt`).
