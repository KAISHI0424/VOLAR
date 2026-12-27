#!/usr/bin/env python3
"""Counts the Mac jobs GitHub dropped (docs/ci-mac-jobs.md).

    tools/mac_jobs.py fetch 2026-12-10 jobs.json   # asks GitHub, with `gh api`
    tools/mac_jobs.py count jobs.json [UNTIL]      # prints the page's tables
    tools/mac_jobs.py main [main.json]             # the Mac jobs of main's last merges

`fetch` saves every Mac job of the workflows with one, all attempts; `count`
reads that file (up to UNTIL, such as 2026-12-25, not included). A job was
dropped if GitHub cancelled it with "The job was not acquired by Runner". A
re-run copies the jobs that had passed into its own list, with their old
times: such a copy counts once, as the job it is. Pull requests' jobs run on
Intel Macs and `main`'s on Apple chips under the same names, so jobs saved
with their `labels` are counted by machine too.

`main` is the look after each merge that CLAUDE.md asks for: the state of each
Mac job of `main`'s last three commits, from GitHub or from a saved file. It
ends with exit code 1 when a job's newest run failed or was dropped: a later
commit holds the ones before it, so its run stands for theirs too. From GitHub
it also lists the warnings that any job of the newest commit left though it
passed, the Mac ones or not, such as a coverage report that lacks some test
programs; those don't change the exit code.

VOLAR_CI_REPO names another repository than KAISHI0424/VOLAR.
"""

import json
import os
import statistics
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime

REPO = "repos/" + os.environ.get("VOLAR_CI_REPO", "KAISHI0424/VOLAR")
WORKFLOWS = ["ci.yml", "python.yml", "vscode.yml", "release-py.yml", "release.yml"]
JOB_FIELDS = ["id", "name", "status", "conclusion", "created_at", "started_at", "completed_at", "run_attempt"]


def api(path):
    """GitHub's answer to a GET of `path`."""
    out = subprocess.run(["gh", "api", path], capture_output=True, text=True, check=False)
    if out.returncode != 0:
        sys.exit(f"{path}: {out.stderr.strip()}")
    return json.loads(out.stdout)


def pages(path, key):
    """The items under `key` of every page of the list at `path`."""
    items, n = [], 1
    while True:
        page = api(f"{path}&per_page=100&page={n}")[key]
        items += page
        if len(page) < 100:
            return items
        n += 1


def mac_jobs(repo, workflow, run):
    """The Mac jobs of `run`, all attempts, with the annotations of the cancelled ones."""
    jobs = []
    for j in pages(f"{repo}/actions/runs/{run}/jobs?filter=all", "jobs"):
        if "macos" not in j["name"] and "darwin" not in j["name"]:
            continue
        job = {"workflow": workflow, "run": run, **{k: j[k] for k in JOB_FIELDS}, "labels": j.get("labels", [])}
        if j["conclusion"] == "cancelled" and not j["runner_name"]:
            job["annotations"] = [a["message"] for a in api(f"{repo}/check-runs/{j['id']}/annotations")]
        jobs.append(job)
    return jobs


def fetch(since, repo=REPO):
    """Every Mac job of the runs created from day `since` on."""
    runs = [
        (w, r["id"])
        for w in WORKFLOWS
        for r in pages(f"{repo}/actions/workflows/{w}/runs?created=>={since}", "workflow_runs")
    ]
    with ThreadPoolExecutor(4) as pool:
        found = pool.map(lambda x: mac_jobs(repo, *x), runs)
        return [j for jobs in found for j in jobs]


def fetch_main(commits=3, repo=REPO):
    """The Mac jobs of the last `commits` commits of main that started a run."""
    runs = [
        (r["head_sha"], r["created_at"], w, r["id"])
        for w in WORKFLOWS
        for r in api(f"{repo}/actions/workflows/{w}/runs?branch=main&event=push&per_page={commits}")["workflow_runs"]
    ]
    first = {}
    for sha, created, _, _ in runs:
        first[sha] = min(created, first.get(sha, created))
    last = sorted(first, key=first.get)[-commits:]
    found = []
    for sha, _, workflow, run in sorted(runs, key=lambda r: (first[r[0]], WORKFLOWS.index(r[2]))):
        if sha in last:
            found += [{**j, "commit": sha} for j in mac_jobs(repo, workflow, run)]
    return found


def warnings(sha, repo=REPO):
    """The warnings of the jobs of commit `sha` that passed: `(words, jobs' names)`, those with the same first sentence once."""
    found = {}
    for run in pages(f"{repo}/commits/{sha}/check-runs?filter=latest", "check_runs"):
        if run["conclusion"] != "success" or not run["output"]["annotations_count"]:
            continue
        for a in api(f"{repo}/check-runs/{run['id']}/annotations"):
            if a.get("annotation_level") != "notice":
                words = " ".join(a["message"].split()).split(". ")[0].rstrip(".")
                names = found.setdefault(words, [])
                if run["name"] not in names:
                    names.append(run["name"])
    return [(words, sorted(names)) for words, names in sorted(found.items())]


def report_warnings(sha, found):
    lines = [f"Warnings of jobs that passed on {sha[:7]}: {len(found) or 'none'}."]
    return "\n".join(lines + [f"  {words}: {', '.join(names)}" for words, names in found])


def state(job):
    """What came of a job, in a word."""
    if job["status"] != "completed":
        return "running" if job["status"] == "in_progress" else "waiting"
    if job["conclusion"] == "success":
        return "passed"
    if job["conclusion"] == "cancelled":
        return "dropped" if any("not acquired" in a for a in job.get("annotations", [])) else "cancelled"
    return "failed"


def report_main(jobs):
    """Each commit's Mac jobs with the state of their last attempt, and whether one needs a look."""
    last = {}
    for j in jobs:
        key = (j["commit"], j["workflow"], j["name"])
        if key not in last or (j["run_attempt"], j["id"]) > (last[key]["run_attempt"], last[key]["id"]):
            last[key] = j
    lines, commit = [], None
    for (sha, _, name), j in last.items():
        if sha != commit:
            lines.append(f"{sha[:7]}:")
            commit = sha
        url = f"https://github.com/{REPO.removeprefix('repos/')}/actions/runs/{j['run']}/job/{j['id']}"
        lines.append(f"  {state(j):<9} {name}  {url}")
    newest = {(w, name): j for (_, w, name), j in last.items()}
    look = sum(state(j) in ("failed", "dropped") for j in newest.values())
    lines.append(f"The newest run of each job: {look or 'none'} failed or dropped.")
    return "\n".join(lines), look


def time(text):
    return datetime.fromisoformat(text.replace("Z", "+00:00"))


def outcome(job):
    """ "ran", "dropped", or None: not over, a copy of an earlier attempt's, or cancelled by a push or a person."""
    if job["status"] != "completed" or time(job["started_at"]) < time(job["created_at"]):
        return None
    if job["conclusion"] in ("success", "failure"):
        return "ran"
    if any("not acquired" in a for a in job.get("annotations", [])):
        return "dropped"
    return None


def machine(job):
    """The machine a job asked for: "Intel" or "Apple", or "" for one saved without its labels."""
    labels = job.get("labels", [])
    return "Intel" if any("intel" in x for x in labels) else "Apple" if labels else ""


def share(ran, dropped):
    return f"{100 * dropped / (ran + dropped):.0f}%" if ran + dropped else "-"


def count(jobs, until=None):
    """The counts of `jobs`: by job and machine, by day, by machine, the retries of each dropped job, and the hours until it ran."""
    kept = [j for j in jobs if until is None or j["created_at"] < until]
    by_job, by_day, by_machine, chains = {}, {}, {}, {}
    for j in sorted(kept, key=lambda j: (j["created_at"], j["run_attempt"], j["id"])):
        o = outcome(j)
        if o is None:
            continue
        counted = (
            (by_job, (j["name"], j["workflow"], machine(j))),
            (by_day, j["created_at"][:10]),
            (by_machine, machine(j)),
        )
        for table, key in counted:
            table.setdefault(key, {"ran": 0, "dropped": 0})[o] += 1
        chains.setdefault((j["run"], j["name"]), []).append((o, j))
    tries, hours, never = {}, [], 0
    for chain in chains.values():
        if chain[0][0] != "dropped":
            continue
        ran = next((k for k, (o, _) in enumerate(chain) if o == "ran"), None)
        if ran is None:
            never += 1
            continue
        tries[ran] = tries.get(ran, 0) + 1
        hours.append((time(chain[ran][1]["started_at"]) - time(chain[0][1]["created_at"])).total_seconds() / 3600)
    return {
        "jobs": by_job,
        "days": by_day,
        "machines": by_machine,
        "tries": dict(sorted(tries.items())),
        "never": never,
        "hours": hours,
    }


def report(c):
    """The counts as Markdown tables."""
    # A column for the machine, when any job was saved with it.
    apart = any(c["machines"].keys() - {""})
    head, rule = ("Machine | ", "---------|") if apart else ("", "")
    lines = [
        f"| Job | Workflow | {head}Ran | Dropped | Share dropped |",
        f"|-----|----------|{rule}-----|---------|---------------|",
    ]
    for (name, workflow, mac), n in sorted(
        c["jobs"].items(), key=lambda x: (WORKFLOWS.index(x[0][1]), x[0][0], x[0][2])
    ):
        cell = f"{mac or 'unknown'} | " if apart else ""
        lines.append(f"| {name} | `{workflow}` | {cell}{n['ran']} | {n['dropped']} | {share(**n)} |")
    if apart:
        lines += ["", "| Machine | Ran | Dropped | Share dropped |", "|---------|-----|---------|---------------|"]
        for mac, n in sorted(c["machines"].items()):
            lines.append(f"| {mac or 'unknown'} | {n['ran']} | {n['dropped']} | {share(**n)} |")
    lines += ["", "| Day | Ran | Dropped | Share dropped |", "|-----|-----|---------|---------------|"]
    for day, n in sorted(c["days"].items()):
        lines.append(f"| {day} | {n['ran']} | {n['dropped']} | {share(**n)} |")
    lines += ["", "| Retries a dropped job took | Jobs |", "|----------------------------|------|"]
    lines += [f"| {k} | {n} |" for k, n in c["tries"].items()]
    lines.append(f"| not run again, or never ran | {c['never']} |")
    if c["hours"]:
        middle, most = statistics.median(c["hours"]), max(c["hours"])
        lines += ["", f"From the drop until the job started: {middle:.1f} hours in the middle case, {most:.1f} at most."]
    return "\n".join(lines)


def main(args):
    if len(args) == 3 and args[0] == "fetch":
        jobs = fetch(args[1])
        with open(args[2], "w", encoding="utf-8") as f:
            json.dump(jobs, f, indent=1)
        print(f"{len(jobs)} Mac jobs")
    elif len(args) in (2, 3) and args[0] == "count":
        with open(args[1], encoding="utf-8") as f:
            print(report(count(json.load(f), *args[2:])))
    elif len(args) in (1, 2) and args[0] == "main":
        if len(args) == 2:
            with open(args[1], encoding="utf-8") as f:
                jobs = json.load(f)
        else:
            jobs = fetch_main()
        text, look = report_main(jobs)
        print(text)
        if len(args) == 1 and jobs:
            newest = jobs[-1]["commit"]
            print(report_warnings(newest, warnings(newest)))
        sys.exit(1 if look else 0)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
