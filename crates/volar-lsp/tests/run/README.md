# Answers of `volar/run` for the extension's panel tests

The extension's tests draw the panels from these files instead of running a
case. Each holds what the program answers today, or the part of it that the
panel reads: the test in the last column (all of
`crates/volar-cli/tests/lsp_run.rs`) runs the case and compares the whole
file, key by key, bit for bit with glibc's math library and to 1e-12 of the
largest number elsewhere. `tools/update_snapshots.py` rewrites them.

| File | What it holds | Compared by |
|---|---|---|
| `b737.json` | b737 case 1 with its derivatives | `derivatives_are_volar_derivs_json_and_the_panel_fixtures` |
| `b737-critical.json` | b737 case 1 with each strip's critical Mach number | `critical_mach_gives_each_strip_its_critical_mach_number` |
| `b737-downwash.json` | b737 case 1 with two vortices along the chord: where the flow at each one comes from | `downwash_is_the_normalwash_of_the_strips` |
| `bd.json` | bd case 1 with its derivatives | `derivatives_are_volar_derivs_json_and_the_panel_fixtures` |
| `bd-2.json` | bd case 2, for the comparison of two cases | `derivatives_are_volar_derivs_json_and_the_panel_fixtures` |
| `bd-mode-shapes.json` | bd case 1's modes with their eigenvectors | `modes_are_volar_modes_json_and_the_panel_fixture` |
| `bd-modes.json` | the same without the eigenvectors | `modes_are_volar_modes_json_and_the_panel_fixture` |
| `bd-modes-aft.json` | bd's modes with the centre of gravity aft of the neutral point | `modes_at_an_aft_cg_are_the_panel_fixture` |
| `bd-shear.json` | bd case 1's shear and bending moment | `shear_is_volar_shears_and_the_panel_fixture` |
| `empty-strips.json` | surfaces without a loaded strip | `empty_strips_fixture` |
| `supra-shear.json` | supra case 5's shear and bending moment, with what the outer wing hands over (`joints`) | `shear_is_volar_shears_and_the_panel_fixture` |
| `vanilla-dcp.json` | vanilla case 1's Delta Cp by strip | `elements_give_each_strip_its_delta_cp` |
| `greff-slopes.json` | greff's control derivatives with the slopes of `volar derivs --trefftz-slopes` | `both_planes_add_the_right_trefftz_slopes` |
| `plane-margins.json` | how far plane's derivatives can change before a mode crosses neutral stability | `margins_are_volar_modes_and_the_panel_fixture` |
| `testdes-designs.json` | testdes's derivatives by its five design variables | `design_derivatives_are_the_panel_fixture` |
| `vanilla-modes.json` | vanilla's modes with `moved_by_cores` and the note of `volar modes` on its wake cores | `modes_with_the_cores_note_are_the_panel_fixture` |
| `vanilla-pressures.json` | vanilla case 1's pressures on both sides by strip | `elements_give_each_strip_its_delta_cp` |
| `vanilla-strip-table.json` | vanilla case 1 with the strip columns of the tables | `vanilla_strip_table_fixture` |
| `vanilla-trim-convergence.json` | how far vanilla's trim to a lift by its elevator is from a fine mesh's | `trim_convergence_is_volar_trims_and_the_panel_fixture` |
| `vanilla-strips.json` | vanilla case 1's strips for the 3D view's colours | `vanilla_strip_fixture` |

The stand-in `volar` program of the extension's tests
(`editors/vscode/test/stand-in`) answers from these too. Its `summary.json`,
a sweep's summary, is compared by `the_stand_ins_summary_is_the_programs` in
`crates/volar-cli/tests/lsp_sweep_summary.rs`.
