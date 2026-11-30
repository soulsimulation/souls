"""#5650, not for merging: reads two `every_walk` outputs (main's, then the fix's) and applies the rule in #5650's
comment 7287687377. `compare.py walks <main> <fix>` or `compare.py places <fix>` (the places of the fix's stretches, for
`lines_at`) or `compare.py stretches <fix> <main's lines_at output>`. It reads those files and only prints."""
import ast
import sys

NEAR = 100_000
ELEVEN = "110.0 129.3 139.3 146.2 202.2 308.0 334.2 359.0 477.2 487.2 488.2".split()


def load(path, end):
    walks, steps, searches, lines, done = {}, {}, {}, [], False
    for raw in open(path):
        f = raw.split()
        if not f:
            continue
        if f[0] == "W":
            walks[f[1]] = f[2:]
        elif f[0] == "T":
            steps.setdefault(f[1], []).append(f[2:])
        elif f[0] == "S":
            searches.setdefault(f[1], []).append(f[2:])
        elif f[0] == "L":
            lines.append(raw.strip())
        elif raw.strip() == end:
            done = True
    assert done, "NO RESULT: %s does not end as it must" % path
    for walk, s in steps.items():
        assert [int(x[0]) for x in s] == list(range(len(s))), "NO RESULT: steps of " + walk
    return walks, steps, searches, lines


def blocked(off, put):
    return put != "true" or int(off) > NEAR


def walks(main_path, fix_path):
    mw, ms, msearch, _ = load(main_path, "EVERY WALK DONE")
    fw, fs, _, _ = load(fix_path, "EVERY WALK DONE")
    assert set(mw) == set(fw), "NO RESULT: not the same walks"
    planned_count = sum(w[0] != "no-plan" for w in mw.values())
    print("walks: %d, with a plan in main: %d" % (len(mw), planned_count))
    for name, steps in (("main", ms), ("fix", fs)):
        bad = {w: [s for s in st if s[3] != "-" and blocked(s[5], s[6])] for w, st in steps.items()}
        bad = {w: b for w, b in bad.items() if b}
        print("HEADED at a point that is not clear, %s: %d steps in %d walks; the flight's walk: %d steps"
              % (name, sum(map(len, bad.values())), len(bad), len(bad.get("flight", []))))
    changed = []
    for w in mw:
        if w == "flight" or mw[w][0] == "no-plan" or fw[w][0] == "no-plan":
            if mw[w][0] != fw[w][0] and w != "flight":
                print("PLAN DIFFERS", w, mw[w], fw[w])
            continue
        a, b = [x[1:3] for x in ms[w]], [x[1:3] for x in fs[w]]
        if a == b:
            continue
        first = next((i for i in range(min(len(a), len(b))) if a[i] != b[i]), min(len(a), len(b)))
        step = first - 1
        plan = [s for s in msearch.get(w, []) if int(s[0]) <= step and blocked(s[6], s[7])]
        strict = [s for s in ms[w] if int(s[0]) < step and s[3] != "-" and blocked(s[5], s[6])]
        at_it = [s for s in ms[w] if int(s[0]) <= step and s[3] != "-" and blocked(s[5], s[6])]
        changed.append((w, step, plan, strict, at_it))
    print("changed walks: %d" % len(changed))
    unexplained = [c for c in changed if not c[2] and not c[3]]
    print("changed and not explained (not planned, not headed before the first step that differs): %d %s"
          % (len(unexplained), " ".join(c[0] for c in unexplained)))
    for w in ELEVEN:
        hit = [c for c in changed if c[0] == w]
        if not hit:
            print("ELEVEN %s: not changed here" % w)
            continue
        _, step, plan, strict, at_it = hit[0]
        print("ELEVEN %s: first step that differs %d; planned not clear %d; headed not clear before it %d, up to it %d"
              % (w, step, len(plan), len(strict), len(at_it)))
        for s in plan[:1]:
            print("   planned at row %s, %s: (%s, %s) to (%s, %s) um; the check ended %s um off, put there: %s"
                  % (s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]))
    over = []
    print("TIMES walk main_ms fix_ms (changed walks; * is over the limit or not reached)")
    cells = []
    for w, _, _, strict, _ in changed:
        a, b = int(mw[w][1]), int(fw[w][1])
        ok = fw[w][0] == "true" and (a >= 0 and b - a <= max(1000, a // 10))
        if not ok:
            refused = mw[w][2] != "-"
            over.append((w, a, b, fw[w][0], "exception" if strict or refused else "NO EXCEPTION"))
        cells.append("%s %d %d%s" % (w, a, b, "" if ok else " *"))
    print("; ".join(cells))
    print("over the limit or not reached: %d" % len(over))
    for o in over:
        print("   OVER", *o)
    print("main's walks not reached:", [w for w in mw if mw[w][0] == "false"])
    print("the fix's walks not reached:", [w for w in fw if fw[w][0] == "false"])


def parts(raw):
    return [x.split() for x in raw.split(" | ")]


def places(fix_path):
    _, _, _, lines = load(fix_path, "EVERY WALK DONE")
    seen = []
    for raw in lines:
        head, at = parts(raw)[:2]
        line = "%s %s %s" % (head[1], at[0], at[1])
        if line not in seen:
            seen.append(line)
            print(line)


def stretches(fix_path, main_lines):
    _, _, _, lines = load(fix_path, "EVERY WALK DONE")
    main, done = {}, False
    for raw in open(main_lines):
        if raw.startswith("M "):
            f = raw.split(" ", 4)
            main[(f[1], f[2], f[3])] = ast.literal_eval(f[4])
        done = done or raw.strip() == "LINES DONE"
    assert done, "NO RESULT: main's lines"
    flight = [x for x in lines if x.startswith("L flight ")]
    print("stretches found by the old check: %d, %d of them the flight's" % (len(lines), len(flight)))
    print("lines they are in, without the flight's: %d"
          % len({tuple(parts(x)[0][1:3]) for x in lines if not x.startswith("L flight ")}))
    total = {}
    for raw in lines:
        head, at, rounded, unrounded, checks, far, headed = parts(raw)
        walk, row, n, code = head[1:5]
        a, b = [int(x) for x in rounded[:2]], [int(x) for x in rounded[2:]]
        pts = main[(walk, at[0], at[1])]
        on_main = any(pts[i] == a and pts[i + 1] == b for i in range(len(pts) - 1))
        r_bad, u_bad = blocked(checks[0], checks[1]), blocked(checks[2], checks[3])
        if u_bad:
            what = "not clear unrounded: " + code
        elif r_bad:
            what = "rounding only"
        else:
            what = "clear by the engine check both ways"
        total[what] = total.get(what, 0) + 1
        print("%s row %s stretch %s made by %s: %s; check off (um) rounded %s %s, unrounded %s %s; mm off the ground, "
              "thing, mm from its side: rounded %s, unrounded %s; headed %s steps, %s not clear; on main: %s; "
              "rounded %s, unrounded %s"
              % (walk, row, n, code, what, checks[0], checks[1], checks[2], checks[3], "/".join(far[:3]),
                 "/".join(far[3:]), headed[0], headed[1], on_main, rounded, unrounded))
    print("TOTAL", total)


if __name__ == "__main__":
    {"walks": walks, "places": places, "stretches": stretches}[sys.argv[1]](*sys.argv[2:])
