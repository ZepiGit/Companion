"""Gate items that only test-support code uses.

Runs the feature-less clippy for a crate directory, reads rustc's JSON diagnostics and puts
`#[cfg(any(test, feature = "test-support"))]` in front of every item reported as dead code or
as an unused import. Repeats until the build is clean or nothing can be applied.

usage: python gate_unused.py <cargo-dir> <path-prefix-allowed> [cargo args...]
"""
import json, re, subprocess, sys, collections, pathlib

GATE = '#[cfg(any(test, feature = "test-support"))]'
cargo_dir, allowed = sys.argv[1], sys.argv[2].replace("\\", "/")
extra = sys.argv[3:]
repo = pathlib.Path(__file__).resolve().parents[2]


def diagnostics():
    out = subprocess.run(["cargo", "clippy", "--message-format=json", "--keep-going", *extra],
                         cwd=cargo_dir, capture_output=True, text=True, encoding="utf-8", errors="replace").stdout
    found = []
    for line in out.splitlines():
        if not line.startswith("{"):
            continue
        try:
            msg = json.loads(line)
        except ValueError:
            continue
        if msg.get("reason") != "compiler-message":
            continue
        m = msg["message"]
        code = (m.get("code") or {}).get("code")
        spans = [s for s in m.get("spans", []) if s.get("is_primary")]
        if not spans:
            continue
        s = spans[0]
        found.append((m["level"], code, s["file_name"].replace("\\", "/"), s["line_start"], s["line_end"], s.get("text", []), m["message"]))
    return found


def resolve(file_name):
    p = pathlib.Path(file_name)
    if not p.is_absolute():
        p = (pathlib.Path(cargo_dir) / p)
        if not p.exists():
            p = repo / file_name
    return p.resolve()


def gate_item(lines, idx):
    """Insert the gate above the item whose identifier sits on line idx (0-based)."""
    start = idx
    while start > 0 and re.match(r"\s*(///|//!|#\[|#!\[)", lines[start - 1]):
        start -= 1
    for k in range(start, idx + 1):
        if GATE in lines[k]:
            return False
    indent = re.match(r"\s*", lines[idx]).group(0)
    lines.insert(start, indent + GATE)
    return True


def gate_import(lines, idx, end, names):
    stmt = "\n".join(lines[idx:end + 1])
    indent = re.match(r"\s*", lines[idx]).group(0)
    m = re.match(r"(\s*)(pub(?:\([^)]*\))? )?use (.*?)::\{(.*)\};\s*$", stmt, re.S)
    if not m:
        # single-path import: gate the whole statement
        if idx > 0 and GATE in lines[idx - 1]:
            return False
        lines.insert(idx, indent + GATE)
        return True
    vis, prefix, body = m.group(2) or "", m.group(3), m.group(4)
    items = [i.strip() for i in re.split(r",(?![^{]*\})", body) if i.strip()]
    keep = [i for i in items if i not in names]
    moved = [i for i in items if i in names]
    if not moved:
        return False
    new = []
    if keep:
        new.append(f"{indent}{vis}use {prefix}::{{{', '.join(keep)}}};" if len(keep) > 1 else f"{indent}{vis}use {prefix}::{keep[0]};")
    new.append(indent + GATE)
    new.append(f"{indent}{vis}use {prefix}::{{{', '.join(moved)}}};" if len(moved) > 1 else f"{indent}{vis}use {prefix}::{moved[0]};")
    lines[idx:end + 1] = new
    return True


for round_no in range(1, 25):
    diags = diagnostics()
    todo = [d for d in diags if d[1] in ("dead_code", "unused_imports")]
    other = [d for d in diags if d[0] == "error" and d[1] not in ("dead_code", "unused_imports")]
    print(f"round {round_no}: {len(todo)} gateable, {len(other)} other errors")
    if not todo:
        for d in other[:40]:
            print("OTHER", d[1], f"{d[2]}:{d[3]}", d[6][:160])
        break
    by_file = collections.defaultdict(list)
    for d in todo:
        by_file[d[2]].append(d)
    applied = 0
    for file_name, ds in by_file.items():
        path = resolve(file_name)
        rel = str(path).replace("\\", "/")
        if allowed not in rel:
            print("SKIP outside allowed path", rel, ds[0][6][:100])
            continue
        text = path.read_text(encoding="utf-8")
        nl = "\r\n" if "\r\n" in text else "\n"
        lines = text.split(nl)
        # bottom-up so earlier insertions do not shift later line numbers
        seen = set()
        for level, code, _, ls, le, _, message in sorted(ds, key=lambda d: -d[3]):
            if (ls, code) in seen:
                continue
            seen.add((ls, code))
            if code == "unused_imports":
                names = set(re.findall(r"`([^`]+)`", message))
                names = {n.split("::")[-1] for n in names}
                # the span may point inside a multi-line use: find the statement bounds
                i = ls - 1
                while i > 0 and not re.match(r"\s*(pub(\([^)]*\))? )?use ", lines[i]):
                    i -= 1
                j = i
                while j < len(lines) - 1 and ";" not in lines[j]:
                    j += 1
                ok = gate_import(lines, i, j, names)
            elif "field" in message and "never read" in message:
                print("MANUAL field", f"{rel}:{ls}", message[:120]); ok = False
            else:
                ok = gate_item(lines, ls - 1)
            applied += bool(ok)
        path.write_text(nl.join(lines), encoding="utf-8", newline="")
    if not applied:
        print("nothing applicable left")
        for d in todo[:40]:
            print("LEFT", d[1], f"{d[2]}:{d[3]}", d[6][:160])
        break
