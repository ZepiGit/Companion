#!/usr/bin/env bash
# Throwaway: records League's presents for N seconds and summarises frame pacing.
# Usage: pm.sh <label> [seconds]
set -u
label=$1; secs=${2:-20}
S=".scratch/perf-swarm/pm"; mkdir -p "$S"
PM="$LOCALAPPDATA/Microsoft/WinGet/Packages/Intel.PresentMon.Console_Microsoft.Winget.Source_8wekyb3d8bbwe/presentmon.exe"
csv="$S/$label.csv"
"$PM" --process_name "League of Legends.exe" --output_file "$(cygpath -w "$csv" 2>/dev/null || echo "$csv")" \
  --timed "$secs" --terminate_after_timed --no_console_stats --stop_existing_session --session_name "${PM_SESSION:-swarm_pm_$$}" >/dev/null 2>&1
python - "$csv" "$label" <<'PY'
import csv, sys, statistics as st, collections
path, label = sys.argv[1], sys.argv[2]
rows = list(csv.DictReader(open(path, newline='')))
if not rows: print(label, 'no rows'); sys.exit()
cols = rows[0].keys()
ft_col = 'FrameTime' if 'FrameTime' in cols else 'MsBetweenPresents'
dc_col = next((c for c in ('MsBetweenDisplayChange', 'DisplayedTime') if c in cols), None)
def num(r, c):
    try: return float(r[c])
    except (ValueError, KeyError, TypeError): return None
ft = [v for v in (num(r, ft_col) for r in rows) if v is not None and v > 0]
modes = collections.Counter(r.get('PresentMode', '?') for r in rows)
ft_sorted = sorted(ft)
p = lambda q: ft_sorted[min(len(ft_sorted) - 1, int(q * len(ft_sorted)))]
avg = st.mean(ft)
spikes = sum(1 for v in ft if v > 2.5 * avg)
out = f"{label:24} frames={len(ft):5} avg={avg:6.2f}ms fps={1000/avg:6.1f} p99={p(0.99):6.2f} p999={p(0.999):6.2f} max={ft_sorted[-1]:7.2f} spikes>2.5x={spikes:4} modes={dict(modes)}"
if dc_col:
    dc = sorted(v for v in (num(r, dc_col) for r in rows) if v is not None and v > 0)
    if dc: out += f" display_p99={dc[min(len(dc)-1,int(.99*len(dc)))]:.2f} display_max={dc[-1]:.2f}"
print(out)
t_col = next((c for c in ('CPUStartTime', 'TimeInSeconds') if c in cols), None)
if t_col:
    big = [(num(r, t_col), num(r, ft_col), r.get('PresentMode', '?')) for r in rows]
    big = [b for b in big if b[0] is not None and b[1] is not None and b[1] > max(12.0, 2.5 * avg)]
    for t, v, m in big[:40]:
        print(f"  spike t+{t:8.3f}s {v:7.2f}ms {m}")
prev = None
for r in rows:
    m = r.get('PresentMode', '?')
    if m != prev and t_col:
        print(f"  mode  t+{num(r, t_col):8.3f}s -> {m}")
        prev = m
PY
