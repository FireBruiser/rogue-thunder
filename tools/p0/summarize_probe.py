"""Summarize OpenThunder P0 probe stdout logs (no PowerShell JSON quirks)."""
import json, re, statistics, sys
from pathlib import Path
ROOT = Path(r'C:/flight-roguelike')
out_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / 'validation/p0/route-b'
pat = re.compile(r'^\[P0\]\s+([A-Z_]+)\s+t_ms=([0-9.]+)')
runs = []
for f in sorted(out_dir.glob('*.stdout.log')):
    text = f.read_text(encoding='utf-8-sig', errors='replace')
    events = []
    lines = text.splitlines()
    for i, line in enumerate(lines):
        m = pat.match(line)
        if m:
            events.append({'event': m.group(1), 't_ms': float(m.group(2)), 'line': i})
    ev = {e['event']: e['t_ms'] for e in events}
    # Keep first occurrence of each milestone; ENCOUNTER_LIVE etc. are logged once.
    ai_plans = [e['t_ms'] for e in events if e['event'] == 'AI_PLAN']
    ai_execs = [e['t_ms'] for e in events if e['event'] == 'AI_EXECUTE']
    ai_replans = [e['t_ms'] for e in events if e['event'] == 'AI_REPLAN']
    ai_states = [e for e in events if e['event'] == 'AI_STATE']
    runs.append({
        'label': f.name.replace('.stdout.log',''),
        'process_main_ms': ev.get('PROCESS_MAIN'),
        'encounter_live_ms': ev.get('ENCOUNTER_LIVE'),
        'first_frame_ms': ev.get('FIRST_FRAME'),
        'control_armed_ms': ev.get('CONTROL_ARMED'),
        'exit_ms': ev.get('EXIT'),
        'ai_plan_count': len(ai_plans),
        'ai_execute_count': len(ai_execs),
        'ai_replan_count': len(ai_replans),
        'ai_state_count': len(ai_states),
        'first_ai_plan_ms': ai_plans[0] if ai_plans else None,
        'first_ai_execute_ms': ai_execs[0] if ai_execs else None,
        'log': str(f.relative_to(ROOT)).replace('\\','/'),
    })
vals = [r['control_armed_ms'] for r in runs if r['control_armed_ms'] is not None]
summary = {'source': str(out_dir.relative_to(ROOT)).replace('\\','/'), 'run_count': len(runs), 'valid_timing_runs': len(vals)}
if vals:
    vals_sorted = sorted(vals)
    def pct(p):
        if len(vals_sorted) == 1: return vals_sorted[0]
        k = (len(vals_sorted)-1) * p; f = int(k); c = min(f+1, len(vals_sorted)-1); return vals_sorted[f] + (vals_sorted[c]-vals_sorted[f])*(k-f)
    summary['control_armed_ms'] = {'min': round(min(vals),1), 'p50': round(statistics.median(vals),1), 'p95': round(pct(0.95),1), 'max': round(max(vals),1)}
summary['runs'] = runs
(out_dir / 'summary.json').write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding='utf-8')
for r in runs:
    print(f"{r['label']:<18} PROCESS_MAIN={r['process_main_ms']} ENCOUNTER={r['encounter_live_ms']} CONTROL_ARMED={r['control_armed_ms']} plans={r['ai_plan_count']} execs={r['ai_execute_count']}")
if vals: print('CONTROL_ARMED ms:', summary['control_armed_ms'])