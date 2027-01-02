"""T1779: a script using the whole API, checked with `mypy --strict`
against volar.pyi (python.yml); never run."""

import pathlib
from typing import Optional

import numpy as np

import volar


def main(folder: pathlib.Path) -> None:
    model = volar.load(folder / "plane.avl")
    names: list[str] = model.controls
    print(volar.__version__.split("."), model.title, model.n_cases, names, volar.OUTPUTS)
    prepared = model.prepare(1, mach=0.3, xyz_ref=[0.0, 0.0, 0.0], cdref=0.01)
    print(prepared.mach, prepared.xyz_ref, prepared.cdref)
    posed = model.prepare(designs={name: 0.5 for name in model.designs})
    print(posed.evaluate(0.1)["CL"])
    curve = prepared.stall(np.radians(np.linspace(0, 16, 17)), polars=folder / "stall.polars")
    if curve["CLmax"] is not None and curve["onset"] is not None:
        print(curve["CLmax"]["alpha"] - curve["onset"]["alpha"], curve["stalled"].sum(axis=1), curve["message"][0])
    past = volar.stall_polar("test.avl", np.linspace(0, 16, 17), 2, polars="stall.polars", controls={"flap": 5.0})
    flaps = volar.stall_polar("test.avl", range(0, 21, 5), polars="stall.polars", controls={"flap": [0.0, 10.0]})
    print(flaps["flap"], flaps["CLmax"])
    every = volar.stall_polar("test.avl", [0.0, 15.0], controls={"flap": [0.0, 10.0]}, damping=True, each=True)["each"]
    print(every[0]["Clp"], volar.stall_polar("test.avl", [0.0], cg=[0.2, 0.5], autorotation="all", each=True)["each"])
    glides = volar.stall_polar("test.avl", 5.0, cg=[0.2, 0.5], induced_drag=True, speed_polar=True, each=True)
    print(volar.stall_polar("test.avl", [0.0], cg=[0.2, 0.5], at_cl=0.5, at_speed=[30.0], each=True)["each"])
    print(glides["each"][1]["sink"], volar.stall_polar("test.avl", 5.0, induced_drag=True, speed_polar=True)["speed"])
    rolling = volar.stall_polar("test.avl", [0.0, 15.0], polars="stall.polars", damping=True)
    print(rolling["Clp"], prepared.stall(0.1, polars="stall.polars", damping=True)["Cl_d(aileron)"], past["CDvis"])
    print(prepared.stall([0.0, 0.3], polars="stall.polars", damping=True)["roll_reversals"]["Clp"])
    induced = volar.stall_polar("test.avl", 25.0, induced_drag=True)["CDind"]
    print(volar.stall_polar("test.avl", [0.0, 5.0], induced_drag=True, other_drag=0.02)["best_glide"])
    print(volar.stall_polar("test.avl", [0.0, 5.0], controls={"flap": [0.0, 9.0]}, induced_drag=True)["best_glide"])
    print(induced, prepared.stall(0.1, polars="stall.polars", induced_drag=True)["CDind"])
    pushed = volar.stall_polar("test.avl", 25.0, autorotation="all")["faster_right"]
    print(pushed)
    spins = volar.stall_polar("test.avl", [0.0, 25.0], autorotation=True)
    print(spins["p'b/2V_right"], prepared.stall(0.4, polars="stall.polars", autorotation=True)["from_left"])
    held = volar.stall_polar("test.avl", [0.0, 10.0], polars="stall.polars", cm_zero="elevator", cg=0.2)
    print(held["trim(elevator)"], prepared.stall(0.1, polars="stall.polars", cm_zero="elevator")["CLmax"])
    print(volar.stall_polar("test.avl", [0.0, 10.0], polars="stall.polars", cm_zero="elevator", cg=[0.2, 0.5])["CLmax"])
    print(volar.stall_polar("test.avl", 10.0, polars="stall.polars", cm_zero=("elevator", -25, 15))["stops"])
    print(prepared.stall(0.1, polars="stall.polars", cm_zero=("elevator", -25.0, 15.0))["stops"])
    deep = volar.stall_polar("test.avl", [0.0, 30.0], polars="deep.polars", extend_polars=True)
    for flapped in prepared.stall([0.1, 0.3], polars="stall.polars", deflections={"flap": [0.0, 10.0]}):
        print(flapped["CLmax"])
    placed = prepared.stall([0.1, 0.3], polars="stall.polars", cm_zero="elevator", xyz_ref=[[0.2, 0, 0], [0.4, 0, 0]])
    print([one["CLmax"] for one in placed])
    print(deep["CL"].max(), prepared.stall(0.5, polars="deep.polars", extend_polars=True)["CLmax"])
    glide = prepared.stall([-0.1, 0.0, 0.1], polars="stall.polars", induced_drag=True, refine=True)["best_glide"]
    print(glide["refined"]["CL/CD"] if glide is not None and "refined" in glide else None)
    whole = prepared.stall([-0.1, 0.0, 0.1], polars="stall.polars", induced_drag=True, other_drag=0.02)["best_glide"]
    print(whole["CL/CD"] / whole["other_drag"] if whole is not None and "other_drag" in whole else None)
    longest = prepared.stall([0.0, 0.1], polars="stall.polars", induced_drag=True)
    print(longest["least_sink"]["sink"] if "least_sink" in longest else None)
    slowest = longest["least_sink"] if "least_sink" in longest else None
    print(slowest["refined"]["sink"] if slowest is not None and "refined" in slowest else None)
    print(prepared.stall([0.0, 0.1], polars="stall.polars", induced_drag=True, speed_polar=True)["sink"])
    own = prepared.stall([0.0, 0.1], polars="stall.polars", own_speed=True)
    print(own["own_speed"].max() if "own_speed" in own else None, volar.stall_polar("test.avl", [0.0], own_speed=True)["CL"])
    print(whole["speed"] / whole["sink"] if whole is not None and "speed" in whole and "sink" in whole else None)
    lifted = volar.stall_polar("test.avl", [0.0, 10.0], polars="stall.polars", at_cl=0.8)["at_CL"]
    flown = volar.stall_polar("test.avl", [0.0, 10.0], polars="stall.polars", at_speed=[30.0, 40.0])["at_speed"]
    if isinstance(flown, list):
        print(flown[0]["speed"], flown[0]["CL"], flown[1]["alpha"])
    lifted_too = prepared.stall([0.0, 0.1], polars="stall.polars", at_cl=0.8)["at_CL"]
    lifted_all = prepared.stall([0.0, 0.1], polars="stall.polars", at_cl=[0.6, 0.8])["at_CL"]
    if not isinstance(lifted, list) and not isinstance(lifted_too, list) and isinstance(lifted_all, list):
        print(lifted["alpha"] is not None and lifted["Cm"] + lifted_too["CDvis"], lifted_all[1]["message"])
    fine = volar.stall_polar("test.avl", [0.0, 10.0, 20.0], polars="stall.polars", refine=True)["refined"]
    print(fine["CL"] if fine is not None else None, prepared.stall([0.1, 0.3], polars="stall.polars", refine=True)["refined"])
    print(volar.solve("supra.avl", designs={"twist": 1.5})["totals"], volar.grid("supra.avl", {"alpha": [0.0]}, designs={}))
    print(past["CL"].max(), past["stalled"][past["on_branch"]], past["message"][0])
    outputs: dict[str, float] = prepared.evaluate(0.1, 0.0, [0.0, 0.0, 0.0], [1.0], fast=True)
    arrays = prepared.evaluate_arrays(alpha=0.1)
    batch: list[dict[str, float]] = prepared.evaluate_batch([{"alpha": 0.1}], fast=False)
    table = prepared.derivatives_batch([{"alpha": 0.1}], axes="body", columns=["CXu", "CZ_d(flap)"])
    print(table["CXu"].mean(), prepared.evaluate_batch([{}], fast=True, columns=["CL"])["CL"].shape)
    slopes = prepared.derivatives_batch([{"alpha": 0.1, "designs": {"twist": 1.0}}, {}], fast=True)
    print(prepared.evaluate(designs={"twist": 1.5})["CL"], prepared.evaluate_arrays(designs={"twist": 1})["cl"], prepared.derivatives(designs={}))
    print(prepared.derivatives_batch({"alpha": table["CXu"], "beta": 0.1}), prepared.evaluate_batch({"alpha": [0.1]}, columns=["CL"])["CL"])
    print(slopes[0]["neutral_point"], prepared.derivatives_batch([{}], axes="body", polars="a.polars")[0]["derivatives"])
    trimmed = prepared.trim(case=2, cl=0.5)
    solved: dict[str, float] = prepared.evaluate(**trimmed["state"])
    steps: int = trimmed["iterations"]
    print(trimmed["outputs"]["CD"] - solved["CD"], steps, prepared.trim(alpha=0.05)["state"]["delcon"][0])
    polar_trimmed = prepared.trim(cl=0.5, polars=folder / "test.polars")
    past_the_table: list[int] = [c["strip"] for c in polar_trimmed["clamped"] if c["reynolds"]]
    print(polar_trimmed["state"]["alpha"], past_the_table)
    with_side = prepared.evaluate(**polar_trimmed["state"], polars=folder / "test.polars")
    drag: float = with_side["CD"]
    side_strips = prepared.evaluate_arrays(alpha=0.1, polars="test.polars")
    kt_modes = volar.modes("test.avl", polars="test.polars", karman_tsien=True, kappa=0.95)
    print(kt_modes["near_critical_strips"], volar.strip_polars("test.avl", 2.0, karman_tsien=True)["cd"])
    print(volar.strip_polars("test.avl", 2.0, critical_mach=True, kappa=0.95)["mcr"])
    print(volar.strip_polars("test.avl", 2.0, critical_mach=True, wave_drag=0.95)["cdw"])
    print(volar.solve("test.avl", polars="test.polars", wave_drag=0.9)["cdw"] * 1e4)
    stalling = volar.solve("test.avl", polars="test.polars", decamber=True, whole_angles=True)
    margins = [s["margin"] for s in stalling["decambered"]["strips"] if s["margin"] is not None]
    print(min(margins) > 0.5, stalling["whole_angles_decambered"]["stalled"][0] + 1)
    trims = volar.solve("test.avl", cl=0.4, trim_convergence=True)["trim_convergence"]
    shifts: dict[str, float] = {of["name"]: of["error"] for of in trims["moved"]}
    print(shifts, trims["CL"]["twice"] - trims["CDind"]["extrapolated"])
    carried = volar.solve("test.avl", polars="deep.polars", decamber=True, extend_polars=True)
    print(carried["extended_polars"]["left"] + 1, carried["decambered"]["made_up"][0] + 1)
    print(volar.loads("test.avl", polars="test.polars", wave_drag=0.9)["cdw"])
    print(volar.modes("test.avl", polars="test.polars", wave_drag=0.9)["wave_drag"])
    kt_trim = prepared.trim(polars="test.polars", karman_tsien=True, kappa=0.95)
    print(kt_trim["critical_mach_strips"], prepared.evaluate(polars="t.polars", karman_tsien=True)["karman_tsien"])
    print(drag, with_side["swept"], side_strips["cdv"].sum(), side_strips["clamped"])
    for state in prepared.evaluate_batch([{"alpha": 0.1}], polars="test.polars"):
        print(state["CL"], [c["strip"] for c in state["clamped"]])
    rows: int = arrays["le"].shape[0]
    first: float = float(arrays["chord"][0])
    print(outputs["CL"], rows, first, arrays["outputs"]["CL"], batch[0]["CD"])
    sweep_file = folder / "sweep.toml"
    text: str = volar.sweep_csv(sweep_file, fast=None)
    some: str = volar.sweep_csv(sweep_file, points=[[0.0, 1.0]])
    done: str = volar.rerun_failed(sweep_file, folder / "out.csv", fast=False)
    tables: str = volar.failed_parameters(sweep_file, folder / "out.csv")
    print(len(some), len(done))
    columns = volar.sweep(sweep_file)
    pair = volar.sweep(sweep_file, summary=True)
    points = volar.sweep_points(sweep_file)
    best = volar.sweep_best(folder / "out.csv", "CD", per="CL")
    top = volar.sweep_best(text=text, column="e", greatest=True)
    turn = volar.sweep_best(folder / "out.csv", "CD", between=True)["rows"][0]["between"]
    print(turn["at"], turn["beside"] or turn["why"])
    slow = volar.sweep_best(text=text, column="CD", where="Mach = 0.3")
    both = volar.sweep_first(folder / "out.csv", "CL", 0.5, where=["Mach = 0.3", "alpha > 0"])
    few = volar.sweep_summary(columns, where=("row > 2",))
    print(slow["rows"], both["rows"], few["solved"])
    print(best["rows"][0]["outputs"]["CD"], top["rows"][0]["parameters"]["CL"], top["per"])
    reached = volar.sweep_first(folder / "out.csv", "past_mcr", 0, per="CL")
    crossed = volar.sweep_first(text=text, column="CL", value=0.5)
    line = volar.sweep_first(folder / "out.csv", "CL", 0.5, between=True)["rows"][0]["between"]
    met: Optional[float] = line["at"]
    print(line["parameter"], met, line["before"])
    print(reached["rows"][0]["row"], crossed["value"], [u["at"] for u in reached["unreached"]])
    strongest = volar.sensitivities(sweep_file, "all", sort="CD", top=5)
    volar.sensitivities(sweep_file, ["Sref"], tol=1e-3, columns=["CL"], fast=False)
    finer = volar.sensitivities(sweep_file, "Sref", doubled=True)["paths"][0].get("doubled")
    if finer is not None and finer["derivatives"] is not None:
        print(finer["step"], finer["derivatives"]["CL"], finer["error"])
    counts = volar.sensitivities(sweep_file, "Sref", doubled=True).get("mesh_decides")
    if counts is not None:
        print(counts["signs"] + counts["apart"], counts["numbers"])
    for dim in strongest["paths"]:
        if dim["derivatives"] is not None:
            slope: Optional[float] = dim["derivatives"]["CD"]
            print(dim["path"], dim["value"], slope, dim["error"])
    print(columns["CL"], pair[1]["failed_rows"], points["points"].shape, points["model"].name)
    summary = volar.sweep_summary(folder / "out.csv")
    again = volar.sweep_summary(text=text)
    for c in summary["columns"]:
        least = c["least"]
        if least is not None:
            value: float = least[0]
            row: int = least[1]
            print(c["name"], value, row)
    print(again["solved"] + again["failed"])
    # T2260: volar.modes's typed dicts.
    case = volar.modes(folder / "plane.avl", 1, levels="A,I", mass_sensitivities=True)
    alpha: float = case["state"]["alpha"]
    mach_case = volar.solve(folder / "b737.avl", mach=0.78, critical_mach=True, kappa=0.95)
    mcr: float = mach_case["surfaces"][0]["strips"][0]["mcr"]
    print(mcr, mach_case["critical_mach_strips"], mach_case["kappa"])
    forms = [m["closed_form"] for m in volar.modes(folder / "plane.avl", closed_forms=True)["modes"]]
    print([(f["re"], f["im"], f["off_by"]) for f in forms], [f["with_lag"]["re"] for f in forms if "with_lag" in f])
    matrices = volar.modes(folder / "plane.avl", 1, matrices=True)["matrices"]
    print(sum(matrices["a"][0]), matrices["b"][2][matrices["controls"].index("elevator")], matrices["states"][0])
    with_polars = volar.modes(folder / "test.avl", polars=folder / "test.polars")
    print(with_polars["swept"], with_polars["re_range"], with_polars["modes"][0]["name"])
    for polar_case in volar.modes(folder / "test.avl", None, polars="test.polars"):
        print(len(polar_case["clamped"]), polar_case["case"])
    for mode in case["modes"]:
        zeta: float = mode["damping_ratio"]
        half: Optional[float] = mode["time_to_half"]
        level = mode.get("level")
        if level is not None and level != "worse":
            print(mode["name"], zeta, half, level)
        sens = mode.get("mass_sensitivities")
        if sens is not None:
            print(sens["ixx"]["re"], mode["vector"][0]["state"])
    derivs = volar.derivatives(folder / "plane.avl", 1)
    slope_a: float = derivs["derivatives"]["CLa"]
    split = volar.derivatives(folder / "plane.avl", axes="mixed", by_surface=True)
    print({p["name"]: p["derivatives"]["Cma"] for p in split["by_surface"] if p["kind"] == "surface"})
    pull_up = volar.derivatives(folder / "plane.avl", per_g=True)["per_g"]
    per_g: list[Optional[float]] = [turn["deflection"] for turn in pull_up["controls"]]
    faster = volar.derivatives(folder / "plane.avl", alpha=2.0, per_g=90.0)["per_g"]
    print(faster["maneuver_margin"])
    print(volar.solve(folder / "plane.avl", load_factor=2.0, velocity=70)["totals"]["CL"])
    print(per_g, pull_up["maneuver_point"], pull_up["CL"] + pull_up["pitch_rate"])
    neutral: Optional[float] = derivs["neutral_point"]
    coreless = volar.derivatives(folder / "vanilla.avl", wake_cores=True)["wake_cores"]
    print([pair["downstream"] for pair in coreless["pairs"]], coreless["neutral_point"])
    near_ground = volar.derivatives(folder / "greff.avl", trefftz_slopes=True)["trefftz_slopes"]
    print({slope["name"]: slope["CDff"] for slope in near_ground["controls"]})
    margin: Optional[float] = volar.derivatives(folder / "plane.avl", cg=0.2)["static_margin"]
    at_ten = volar.derivatives(folder / "plane.avl", 1, static_margin=10)["static_margin"]
    print(at_ten, volar.solve(folder / "plane.avl", static_margin=-7.5)["reference"]["xyz"][0])
    body = volar.derivatives(folder / "plane.avl", axes="body")
    print(slope_a, neutral, margin, body["derivatives"]["CXu"], body["controls"][0]["name"])
    setup = volar.load(folder / "plane.avl").prepare()
    lift_slope: float = setup.derivatives(alpha=0.05, fast=True)["derivatives"]["CLa"]
    polar_derivs = setup.derivatives(0.05, polars="test.polars", karman_tsien=True, kappa=0.95)
    print(polar_derivs["swept"], polar_derivs["critical_mach_strips"])
    print(lift_slope, setup.derivatives(0.05, axes="body")["designs"])
    answer = volar.solve(folder / "plane.avl", 1, elements=True)
    vortex = volar.solve(folder / "plane.avl", 1, elements="gamma,force")
    tip = vortex["surfaces"][0]["strips"][0]
    print(sum(tip["gamma"]), tip["force"][0][2])
    wash = volar.solve(folder / "plane.avl", 1, elements="normalwash")["surfaces"][0]["strips"][0]
    print(sum(wash["normalwash"]["surfaces"][0]), wash["normalwash"]["onset"][0])
    sides = volar.solve(folder / "plane.avl", 1, elements="pressure")["surfaces"][0]["strips"][0]["pressure"]
    if sides is not None:
        print(min(float(cp) for cp in sides["upper"]) - max(float(cp) for cp in sides["lower"]))
    lift: float = answer["totals"]["CL"]
    strip = answer["surfaces"][0]["strips"][0]
    print(lift, strip["cl"], strip["dcp"][0], answer["trim"][-1]["largest_residual"])
    hinge = volar.hinge_moments(folder / "plane.avl", 1)["hinges"][0]
    moment: Optional[float] = hinge["moment"]
    print(hinge["name"], hinge["chinge"] + hinge["deflection"], moment)
    curves = volar.shear(folder / "plane.avl", 1)
    wing = curves["surfaces"][0]
    root: float = float(wing["stations"]["moment"][0])
    print(curves["title"], curves["CL"], wing["name"], wing["y_max"], root)
    loads = volar.loads(folder / "plane.avl", 1, q=500.0)
    up: float = float(loads["force"][loads["kind"] == "surface"][:, 2].sum())
    print(up, loads["q"], int(loads["vortex"][0]))
    wake = volar.survey(folder / "plane.avl", [[5.0, 0.0, 1.0]], 1, alpha=2)
    print(float(wake["velocity"][0, 2]), wake["state"]["Mach"], wake["cp0"].max())
    print(volar.survey("a.avl", up * loads["point"], None)[0]["speed"].shape)
    cp = volar.pressures(folder / "plane.avl", controls={"elevator": 1.0})
    peak: float = float(cp["cp_upper"][cp["surface"] == 0].min())
    print(peak, cp["surfaces"][0], volar.pressures("a.avl", [1, 2])[1]["point_lower"])
    volar.sweep("sweep.toml", progress=print)
    volar.sweep_csv("sweep.toml", progress=lambda done, total: done / total)
    lifts: list[float] = [c["totals"]["CL"] for c in volar.solve(folder / "bd.avl", None)]
    slopes = volar.derivatives(folder / "bd.avl", [1, 2])
    print(lifts, slopes[0]["neutral_point"], len(volar.shear(folder / "bd.avl", range(1, 3))))
    print(volar.hinge_moments(folder / "bd.avl", None)[0]["Sref"])
    print(volar.loads(folder / "bd.avl", [1])[0]["q"])
    print(volar.derivatives(folder / "bd.avl", None, axes="body")[0]["listing"])
    versions = volar.compare(volar.solve("a.avl"), volar.solve("b.avl"))
    print(versions["totals"]["CL"]["change"], versions["surfaces"][0]["CL"]["first"], versions["only_first"])
    for one in volar.compare("a.json", volar.solve("b.avl", None), 1, strips=True):
        print(one["controls"][0]["name"], one["surfaces"][0]["strips"][0]["cl"]["second"], one["first"]["case"])
    table = volar.solve_table(folder / "bd.avl")
    print(float(table["CL"].max()), volar.solve_table(folder / "bd.avl", [1, 2])["case"].size)
    turned = volar.solve(folder / "plane.avl", alpha=2, mach=0.1, controls={"elevator": -1.5})
    print(turned["controls"][0]["deflection"])
    print(volar.derivatives(folder / "plane.avl", axes="body", alpha=1.5)["listing"])
    print(volar.hinge_moments(folder / "bd.avl", None, mach=0.1)[1]["hinges"])
    print(volar.solve_table(folder / "bd.avl", controls={"rudder": 1.0})["Cn"][0])
    print(volar.loads(folder / "plane.avl", 1, q=2, beta=1)["q"])
    polar_loads = volar.loads(folder / "test.avl", polars=folder / "test.polars", couples=True)
    past_edges: list[bool] = [c["cl"] for c in polar_loads["clamped"]]
    every_polar_case = volar.loads(folder / "test.avl", None, polars="test.polars")
    print(polar_loads["force"].sum(), past_edges, every_polar_case[0]["clamped"])
    sweep_theory: bool = polar_loads["swept"]
    print(sweep_theory)
    beam = volar.loads(folder / "plane.avl", 1, per_strip=True, at=0.4)
    print(float(beam["moment"][:, 1].sum()))
    polar_strips = volar.loads(
        folder / "test.avl", [1], polars=folder / "test.polars", per_strip=True
    )
    print(polar_strips[0]["moment"].shape, polar_strips[0]["re_range"])
    twisted = volar.shear(folder / "plane.avl", 1, torsion=True, at=0.4)
    print(float(twisted["surfaces"][0]["stations"]["torsion"][0]))
    side = folder / "test.polars"
    polar_solved = volar.solve(folder / "test.avl", polars=side)
    strips_re: Optional[list[float]] = polar_solved["re_range"]
    kt = volar.solve(folder / "test.avl", mach=0.7, polars=side, karman_tsien=True, kappa=0.95)
    print(kt["karman_tsien"], kt["critical_mach_strips"], volar.solve_table("a.avl", polars=side, karman_tsien=True))
    kt_loads = volar.loads(folder / "test.avl", polars=side, karman_tsien=True)
    print(kt_loads["near_critical_strips"], volar.shear("a.avl", polars=side, karman_tsien=True)["karman_tsien"])
    polar_slopes = volar.derivatives(folder / "test.avl", None, axes="body", polars=side)
    polar_hinges = volar.hinge_moments(folder / "test.avl", 1, polars=side)
    polar_curves = volar.shear(folder / "test.avl", [1], polars=side)
    print(strips_re, polar_slopes[0]["clamped"], polar_hinges["re_range"], polar_curves[0]["clamped"])
    print(volar.solve_table(folder / "test.avl", polars=side)["CD"][0])
    print(volar.shear(folder / "plane.avl", alpha=1)["alpha"])
    grid_columns = volar.grid(folder / "plane.avl", {"alpha": [0, 2], "beta": np.linspace(0, 4, 3)})
    print(volar.grid("supra.avl", {"twist": np.linspace(-2, 2, 3)})["g1"])
    print(list(grid_columns), volar.grid("plane.avl", states=folder / "t.csv", polars=folder / "p"))
    kept = volar.solve(folder / "plane.avl", None, skip=True)
    print(kept[0]["case"], volar.loads(folder / "plane.avl", [1, 2], skip=True)[0]["case"])
    volar.write_csv(grid_columns, folder / "grid.csv", force=True)
    volar.write_eig(volar.modes("bd.avl"), folder / "one.eig", title="Bubble Dancer")
    volar.write_eig(volar.modes("bd.avl", None), folder / "all.eig", force=True)
    read_back: dict[str, object] = volar.read_csv(folder / "grid.csv")
    print(list(read_back))
    print(volar.read_csv(text="alpha,CL,error\n0,0.1,\n")["CL"])
    print(volar.sweep_best(grid_columns, "CD"), volar.sweep_first(grid_columns, "CL", 0.5), volar.sweep_summary(grid_columns))
    strips = volar.strip_polars(folder / "test.avl", [0.0, 4.0], polars=folder / "other.polars")
    second: float = float(strips["cd"][strips["strip"] == 2][0])
    print(second, volar.strip_polars(folder / "test.avl", 2)["table_cm"].shape)
    at_speeds = [volar.modes(folder / "bd.avl", velocity=v, cm_zero="elevator", roll_zero=["aileron"]) for v in (30, 40.0)]
    volar.modes("bd.avl", None, rate_terms=True, lag="along", approximate=True)
    volar.modes("bd.avl", rate_terms=True, lag_pairs=[("Wing", "Horizontal tail")])
    print(at_speeds[0]["state"], volar.modes("bd.avl", None, polars=side, cl=0.5)[0]["swept"])
    calm = volar.response("bd.avl", gust="v", step=1, damper=("rudder", "r", -20), washout=1.5, servo=0.1)
    print(abs(calm["damper"]).max())
    history = volar.response(folder / "bd.avl", 1, control="elevator", step=1, doublet=0.5, rate_terms=True, lag="along")
    print(history["t"][-1], float(volar.response("bd.avl", gust="w", step=2.0, degrees=True)["q_deg"].max()))
    bode = volar.frequency_response(folder / "bd.avl", np.geomspace(0.1, 10, 5), control="elevator")
    print(abs(bode["q"]).max(), volar.frequency_response("bd.avl", 2.0, 1, gust="w")["w"][0].real)
    peaks = volar.frequency_summary(folder / "bd.avl", np.geomspace(0.1, 10, 5), control="elevator")
    print(peaks["q"]["peak_gain"] + 1, volar.frequency_summary("bd.avl", gust="w")["w"]["bandwidth"] is None)
    damper = volar.loop_margins(folder / "bd.avl", "elevator", "q", -0.5, frequencies=np.geomspace(0.1, 10, 5), washout=4.0, servo=0.05)
    print(damper["loop"].get("washout", 0.0) + damper["loop"].get("servo", 0.0), damper["closed_loop"]["stable"], [m["factor"] + 1 for m in damper["gain_margins"]], damper["loop"]["state"].upper())
    print(volar.locus("bd.avl", gain=np.linspace(-1, 0, 5), control="elevator", state="q", degrees=True, washout=2, servo=0.2, crossings=True, levels="B,I")["gain"].min())
    for joint in volar.locus("plane.avl", cg=[0.0, 0.6], crossings=True)["meetings"]:
        print(joint["value"], joint["re"], joint["oscillation"], joint["reals"], joint["does"])
    print(volar.locus(folder / "bd.avl", speed=np.linspace(20, 40, 5), level=True)["eigenvalues"].real.max(), volar.locus("bd.avl", 1, mass=[1.0, 2.0])["mass"], volar.locus("bd.avl", cg=np.linspace(3, 4, 3))["X_cg"])
    every = volar.modes(folder / "bd.avl", None)
    listed = volar.modes(folder / "bd.avl", [1, 2])
    print(alpha, len(every), listed[0]["case"], every[0]["eigenvalues"][0]["im"])
