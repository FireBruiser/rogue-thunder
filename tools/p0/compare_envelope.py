"""Compare our P-40E flight model (ISA + Gagg-Farrar supercharger + WT ram-air) against the WT performance table."""
import json, math
from pathlib import Path

ROOT = Path(r'C:/flight-roguelike')
wt = json.loads((ROOT / 'validation/p0/baseline/wt_static_baseline.json').read_text(encoding='utf-8'))

# Matches `p-40e-warhawk` in game/src/plane_config.rs (calibrated from WT p40e_fm.blk).
P = dict(
    mass=3650.0,
    wing_area=21.93,
    wing_span=11.3665,
    max_power=857555.0,
    static_thrust=18500.0,
    prop_efficiency=0.835,
    wep_multiplier=1.278,
    wep_manifold_ratio=1.16,
    ram_air_factor=0.40,
    engine_friction=0.15,
    critical_altitude=3597.0,
    cd0=0.0211,
    oswald=0.90,
    mach_crit=0.68,
)
g = 9.81
AR = P['wing_span'] ** 2 / P['wing_area']


def isa(h):
    h = max(0.0, h)
    temp = max(288.15 - 0.0065 * h, 216.65)
    if h <= 11000.0:
        pressure = 101325.0 * (temp / 288.15) ** 5.2561
    else:
        pressure = 22632.0 * math.exp(-(h - 11000.0) / 6341.62)
    rho = pressure / (287.05 * temp)
    a = math.sqrt(1.4 * 287.05 * temp)
    return rho, pressure, a


rho_crit_mil, _, _ = isa(P['critical_altitude'])


def engine_power_factor(h, V, wep):
    rho, pressure, _ = isa(h)
    q = 0.5 * rho * V * V
    rho_in = rho * (1.0 + P['ram_air_factor'] * q / max(pressure, 1.0))
    rho_crit = rho_crit_mil * (P['wep_manifold_ratio'] if wep else 1.0)
    if rho_in >= rho_crit:
        return 1.0
    fric = P['engine_friction']
    return max(0.0, ((rho_in / rho_crit) - fric) / (1.0 - fric))


def thrust(V, h, wep=True):
    pf = engine_power_factor(h, V, wep)
    power = P['max_power'] * pf * (P['wep_multiplier'] if wep else 1.0)
    return min(P['prop_efficiency'] * power / max(V, 25.0), P['static_thrust'])


def drag(V, h):
    rho, _, a = isa(h)
    q = 0.5 * rho * V * V
    cl = P['mass'] * g / (q * P['wing_area'])
    mach = V / a
    mach_drag = (mach - P['mach_crit']) ** 2 * 6.0 if mach > P['mach_crit'] else 0.0
    cd = P['cd0'] + cl * cl / (math.pi * P['oswald'] * AR) + mach_drag
    return q * P['wing_area'] * cd, cl, mach


def solve_level(h, wep=True):
    lo, hi = 40.0, 240.0
    for _ in range(40):
        mid = 0.5 * (lo + hi)
        D, cl, m = drag(mid, h)
        if thrust(mid, h, wep) > D:
            lo = mid
        else:
            hi = mid
    V = 0.5 * (lo + hi)
    D, cl, m = drag(V, h)
    return V, cl, m


def max_climb(h, wep=True):
    best = (-100.0, None, None)
    for i in range(40 * 10, 200 * 10):
        V = i / 10.0
        T = thrust(V, h, wep)
        D, cl, m = drag(V, h)
        if cl > 1.54:
            continue
        vy = (T - D) * V / (P['mass'] * g)
        if vy > best[0]:
            best = (vy, V, cl)
    return best


rows = []
for spec in wt['performance_table']:
    h = spec['altitude_m']
    V, cl, m = solve_level(h, True)
    climb = max_climb(h, True)
    wtV = spec['max_speed_mps']
    wtC = spec['max_climb_mps']
    wtOpt = spec['opt_speed_mps']
    rows.append({
        'alt': h,
        'wt_max_kmh': round(wtV * 3.6, 1),
        'ot_pred_max_kmh': round(V * 3.6, 1),
        'speed_err_pct': round((V - wtV) / wtV * 100, 2),
        'wt_climb': round(wtC, 2),
        'ot_pred_climb': round(climb[0], 2),
        'climb_err_pct': round((climb[0] - wtC) / wtC * 100, 1),
        'ot_best_climb_kmh': round(climb[1] * 3.6, 1),
        'ot_best_cl_ratio': round(climb[2], 2),
        'wt_opt_kmh': round(wtOpt * 3.6, 1),
    })

out = {
    'model': 'WT-calibrated P-40E config (ISA + Gagg-Farrar supercharger + ram-air, WEP)',
    'params': P,
    'rows': rows,
}
p = ROOT / 'validation/p0/baseline/ot_vs_wt_envelope.json'
p.write_text(json.dumps(out, indent=2), encoding='utf-8')
print('alt  | WT max | OT pred |  err%  | WT climb | OT climb |  err%  | OT best-climb speed')
for r in rows:
    print(
        f"{r['alt']:>4} | {r['wt_max_kmh']:>6} | {r['ot_pred_max_kmh']:>7} | {r['speed_err_pct']:>+5.2f}% | "
        f"{r['wt_climb']:>8} | {r['ot_pred_climb']:>8} | {r['climb_err_pct']:>+5.1f}% | {r['ot_best_climb_kmh']} km/h"
    )
