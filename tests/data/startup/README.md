# What AVL prints when it starts, recorded (T1056)

Plain AVL 3.52 (`tools/build_avl.sh`), run with `GFORTRAN_UNBUFFERED_ALL=y`
under `xvfb-run -a`; each log is the terminal text.

- `load-text.txt`: AVL started on each scenario file of `avl-quirks`,
  `building-names`, `empty-strips` and `missing-shape-files` from the file's
  own folder (`printf 'quit\n' | avl NAME.avl`), a record for each of the 409
  files it loads: `=== <path under tests/data> <length in bytes>`, a line
  end, then AVL's own bytes from the blank line before ` Reading file:` to
  the counts (up to the dashed line before the mass file), and a line end.
  `crates/volar-geom/tests/load_text.rs` compares
  `volar_geom::input::load_avl_text` with it. The 7 files of
  `avl-quirks/cdcl-equal` (T3115) hold a `CDCL` polar of three equal `CL`
  values in other places than `cdcl/c07_all_equal.avl`: after a good polar, in
  a second surface, in every section, for a whole surface, and after an
  airfoil, a control and a design variable.
- `files/odd.*`: a configuration of odd lines (Latin-1 names, a misplaced and
  an unknown keyword, a `CLAF` out of range, a polar for the surface and for a
  section, an airfoil file name with a blank and one with an open quote, a
  body whose file is missing) with a mass file with a bad row and a run file
  with unknown names; `odd.log` is `avl odd < odd.keys` in that folder, and
  the keystrokes `time`, a blank line, `TIME x`, `?` and `quit`.
- `plane-time.keys` / `plane-time.log`: the same keystrokes on
  `avl plane.avl`, in a copy of `reference/avl-3.52/runs`.

- `testdes-fresh.keys` / `testdes-fresh.log` (T1884): `avl testdes` there, a
  sample with neither a `.mass` nor a `.run` file: OPER's `O`, `M`, `DE` and
  `RE` menus, MODE's `T`, `MSET 0`, `MSHO`, then `X`, `FT` and `I`. The menus
  show what AVL's `DEFINI`, `MASINI` and `VARINI` set.

`crates/volar-cli/tests/replay.rs` replays the last three with
`volar replay --start-up`, and every other recorded session with it too.
