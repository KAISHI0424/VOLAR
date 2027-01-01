# AVL 3.52's limits, and what VOLAR does at each

AVL keeps its geometry in fixed-size Fortran arrays (`ADIMEN.INC`, and
local limits in `MAKESURF` and `MAKEBODY`) and fixed-length text
(`CHARACTER*n`). VOLAR has no such arrays, but it reproduces what AVL 3.52
does at each limit, so that a file means the same thing to both programs.
Every row below was found by running scenario files through the reference
AVL; the folders are in `tests/data/avl-quirks/`, each with its AVL log
(`<folder>.txt`). `volar check --limits` prints a file's counts against the
array limits (T257).

AVL's outcomes:

- **stop**: AVL prints a message and ends (`STOP`). VOLAR refuses the file
  with AVL's message.
- **cap**: AVL prints a message and uses the limit. VOLAR warns with AVL's
  message and uses the limit too.
- **past its arrays**: AVL writes past its arrays without a check. VOLAR
  loads the file, keeps the counts, and warns that AVL's results for the
  file can't be trusted (`volar check --limits` marks the count `OVER`).
- **read error**: AVL reports a read error on a later line and does not
  process the file. VOLAR refuses the file at that line.
- **crash**: AVL loads the file but crashes when it runs a case. VOLAR warns.

## Array limits

| Limit | VOLAR constant | Value | AVL's message | AVL does | VOLAR does | Scenarios |
|---|---|---|---|---|---|---|
| Surfaces, images included (`NFMAX`) | `volar_geom::input::NFMAX` | 100 | `SDUPL: Surface array overflow. Increase NFMAX currently 100` | stop when a `YDUPLICATE` image would be surface 101; a 101st surface from the file is built past the arrays (read error at the keyword after it; past its arrays when the file ends with it) | refuses, or warns at the end of file | `nfmax/` |
| Strips (`NSMAX`) | `volar_geom::input::NSMAX` | 500 | `SDUPL: Strip array overflow. Increase NSMAX currently 500` | stop when an image would go over; a surface from the file goes past its arrays | refuses, or warns | `nsmax/`, `strips500/` |
| Vortices (`NVMAX`) | `volar_geom::input::NVMAX` | 5000 | `SDUPL: Vortex array overflow. Increase NVMAX currently 5000` | stop when an image would go over (strips are checked first); a surface from the file goes past its arrays | refuses, or warns | `nvmax/` |
| Bodies, images included (`NBMAX`) | `volar_io::avl::BODY_LIMIT` | 20 | `BDUPL: Body array overflow. Increase NBMAX currently 20` | stop when an image would be body 21; a 21st body from the file is built over body 20, and a run crashes | refuses, or warns (crash) | `nbmax/` |
| Body source-line nodes, all bodies (`NLMAX`) | `volar_io::avl::BODY_NODES_TOTAL_LIMIT` | 500 | `*** MAKEBODY: Array overflow. Increase NLMAX to N` | stop when a body or its image would go over; `BDUPL` writes one stray node more without a check (past its arrays) | refuses, or warns | `nlmax/` |
| Nodes of one body (`KLMAX`) | `volar_io::avl::BODY_NODE_LIMIT` | 101 | `* MAKEBODY: Array overflow.  Increase KLMAX to N` | cap | warns, caps | `klmax/` |
| Chordwise vortices of one surface (`KCMAX`) | `volar_io::avl::CHORD_VORTEX_LIMIT` | 50 | `* MAKESURF: Array overflow.  Increase KCMAX to N` | cap | warns, caps | `kcmax/` |
| Spanwise vortices of one surface (`KSMAX`) | `volar_io::avl::SPAN_VORTEX_LIMIT` | 500 | `* MAKESURF: Array overflow.  Increase KSMAX to N` for a surface `Nspanwise` (cap); `*** MAKESURF: Array overflow. Increase KSMAX to N` for the sum of the sections' `Nspan` (stop) | cap, or stop | warns and caps, or refuses | `kcmax/`, `nspan-sum/` |
| Control variables (`NDMAX`) | `volar_geom::input::NDMAX` | 30 | `*** Too many control variables.  Increase NDMAX to N` | stop when a surface is built with more declared (controls are checked before designs) | refuses | `ndmax/` |
| Design variables (`NGMAX`) | `volar_geom::input::NGMAX` | 20 | `*** Too many design variables.  Increase NGMAX to N` | stop, as for controls | refuses | `ndmax/` |
| `CONTROL` lines, and `DESIGN` lines, of one section (`ICONX`) | `volar_geom::input::ICONX` | 20 | none | the 21st and later lines go to slot 20 (the last one stays); MAKESURF still reads all the lines' slots, so it reads entries past 20 from the next section's slots (that section's own lines, or what an earlier surface left there) | the same slots (`control_slots`, `design_slots`), and warns | `iconx/` |
| Airfoil and body file points (`IBX`) | `volar_io::coords::AVL_MAX_POINTS` | 300 | `*** READBL: Too many airfoil points. Increase IBX to N` (`AFILE`, `BFILE`: over 300); `*** AINPUT: Airfoil array overflow.  Increase IBX ...` (inline `AIRFOIL`: 300 or more) | stop | warns and reads all the points | `point-limits/` |

## Text limits

| Limit | VOLAR constant | Value | AVL does | VOLAR does | Scenarios |
|---|---|---|---|---|---|
| Title (`TITLE`, `CHARACTER*80`) | `volar_io::avl::TITLE_LENGTH` | 80 bytes | keeps the first 80 bytes | keeps the same bytes and warns; a UTF-8 character the cut splits is dropped (T274) | `latin1/` |
| Surface and body names (`STITLE`, `BTITLE`, `CHARACTER*40`) | `volar_io::avl::NAME_LENGTH` | 40 bytes | keeps the first 40 bytes (an image's ` (YDUP)` suffix too) | as for the title | `image-names/`, `latin1/` |
| Control and design names (`DNAME`, `GNAME`, `CHARACTER*16`) | `volar_io::avl::VARIABLE_NAME_LENGTH` | 16 bytes | keeps 16 bytes; a 16-byte control name never matches; a design name over 16 bytes is compared past its slot | the same matching, on AVL's bytes | `ndmax/` |
| Input line (`LINE`, `CHARACTER*256`) | `volar_io::lexer::LINE_LENGTH` | 256 | reads the first 256 bytes | the same 256 bytes, in UTF-8 files too; a character the cut splits is dropped, with a warning (T278) | probe `records`, `utf8-lines/` |
| Numbers on a line (`GETFLT`) | `volar_io::userio::GETFLT_COLUMNS` | 128 | reads numbers from those columns only | the same bytes, in UTF-8 files too; the `.avl` writer refuses longer lines (T606) | probe `records`, `utf8-lines/` |
| `CONTROL` and `DESIGN` numbers (`GETFLT(LINE(NNAME+1:120))`) | `volar_io::avl::NUMBERS_END` | 120 | reads the numbers from those columns only | the same bytes, in UTF-8 files too; a character split at byte 120 is kept whole, so AVL and VOLAR both refuse its number (T278); the `.avl` writer refuses longer lines (T606) | probe `records`, `utf8-lines/` |

## Files whose load text VOLAR does not have in full

`volar check --avl-text` prints the text AVL prints while it loads a file,
byte for byte. For three kinds of file it stops with exit code 2 and names
the reason instead, because AVL reads or writes something there that is not
in the file. In quotes: the words of the message that tell the kind. The
files are the ones among the 409 loads recorded with AVL
(`tests/data/startup/load-text.txt`; folders of `tests/data/`).

- "can't be trusted" (14 files): a limit AVL does not check when it goes over
  it (surfaces, strips, vortices or body nodes of the file's own, not of an
  image), so it writes over other arrays. In these recorded loads the
  overwrite does not reach the text, and the text VOLAR would print is
  AVL's; nothing says so for another file or another build of AVL. Files:
  `avl-quirks/kcmax/s06_both.avl`, `avl-quirks/kcmax/s08_two_surfaces.avl`,
  `avl-quirks/nfmax/f05_plain_101.avl`, `avl-quirks/nfmax/f07_ydup_then_101.avl`,
  `avl-quirks/nfmax/f12_101_then_eof_line.avl`, `avl-quirks/nfmax/f14_101_then_comments.avl`,
  `avl-quirks/nlmax/n05_stray_node_501.avl`, `avl-quirks/nsmax/a05_two_surfaces_501.avl`,
  `avl-quirks/nsmax/a08_ydup_first_then_over.avl`, `avl-quirks/nvmax/b04_one_5050.avl`,
  `avl-quirks/nvmax/b11_two_surfaces_5001.avl`, `avl-quirks/nvmax/b12_ydup_then_over.avl`,
  `avl-quirks/nvmax/b13_both_over.avl`, `avl-quirks/strips500/two_surfaces_500.avl`.
- "keeps body" (4 files): a `BFILE` that is missing or does not read, after
  an earlier airfoil or body file did. AVL builds the body from the points
  it read last and counts it, or fails to with messages of its own; VOLAR
  drops the body with AVL's message for a missing file. Files:
  `avl-quirks/bfile/b03_missing_after_afile.avl`, `avl-quirks/bfile/b09_read_error_after_afile.avl`,
  `avl-quirks/bfile/b19_missing_after_good_body.avl`, `missing-shape-files/m02_missing_bfile.avl`.
- "AVL cuts it inside" (1 file): a line over 256 bytes whose cut splits a
  UTF-8 character. AVL prints the character's first byte, which is not text;
  VOLAR drops the character. File: `avl-quirks/utf8-lines/w05_quote_past_byte_256.avl`.

A `CDCL` polar without a middle point (no `CL` value above or below the
first: all equal, or NaN) has AVL's text too, though AVL looks for the middle point
outside the polar's three values and prints what stands there (T3115). In 225
starts on the 9 recorded files of this kind that was 0 for both numbers of
the drag bucket, and then the line that the previous section has no polar;
builds with other optimisation print the same. A file that `LOAD` reads
later in a session, after other commands, can meet an address of AVL's
memory there, another one in each run: 6 of 25 equal sessions printed
`-0.00000` for two of eight polars. `volar check --avl-text` prints the zeros,
`volar check` warns of the polar, and VOLAR's own numbers use the points as
they are written.

## Files saved with a byte order mark

Some Windows programs start a text file with a byte order mark (T3213).
AVL reads the three bytes of UTF-8's as text of the first line. A title, a
mass file's value or a run file's empty first line does no harm. A comment
on that line becomes the title, and AVL stops at the next line; an airfoil
or body file without a name line loses its first point, which can change the
lift a lot without a message. VOLAR reads such files as AVL does, and
`volar check` and the editor name the mark. A UTF-16 file is no text to AVL.
VOLAR says so and gives AVL's answer to it (a read error, or a flat airfoil),
except that AVL itself crashes on a UTF-16 mass file. The files and AVL's
answers are in `tests/data/marks/`.
