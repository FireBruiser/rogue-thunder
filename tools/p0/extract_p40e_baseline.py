"""Extract authoritative P-40E static reference numbers from local WT extracts."""
import json, re, sys
from pathlib import Path
ROOT = Path(r'C:/flight-roguelike')
ext = ROOT / 'artifacts/local-only/p0-baseline'

def rgx(text, pattern, cast=float, default=None):
    m = re.search(pattern, text, re.M)
    return cast(m.group(1)) if m else default

perf_text = (ext / 'p-40e-performance.blk').read_text(encoding='utf-8-sig')
alt_specs = []
for m in re.finditer(r'altSpecs(\d+)\{(.*?)\}', perf_text, re.S):
    alt = int(m.group(1)); body = m.group(2)
    alt_specs.append({
        'altitude_m': alt,
        'max_speed_mps': rgx(body, r'maxSpeed:r=([0-9.]+)'),
        'opt_speed_mps': rgx(body, r'optSpeed:r=([0-9.]+)'),
        'max_climb_mps': rgx(body, r'maxClimb:r=([0-9.]+)'),
    })
for row in alt_specs:
    row['max_speed_kmh'] = round(row['max_speed_mps'] * 3.6, 1)
    row['opt_speed_kmh'] = round(row['opt_speed_mps'] * 3.6, 1)

fm_text = (ROOT / 'artifacts/local-only/samples/p40e_fm.blk').read_text(encoding='utf-8-sig')
wing_areas = [float(x) for x in re.findall(r'(?:LeftIn|LeftMid|LeftOut|RightIn|RightMid|RightOut):r=([0-9.]+)', fm_text)[:6]]
root_text = (ext / 'p-40e-root.blk').read_text(encoding='utf-8-sig')
ammo = [int(x) for x in re.findall(r'bullets:i=(\d+)', root_text)]
gun_text = (ext / 'gunBrowning50_early.blk').read_text(encoding='utf-8-sig')
speeds = sorted(set(float(x) for x in re.findall(r'\bspeed:r=([0-9.]+)', gun_text)))

data = {
    'reference': 'War Thunder offline client 2.61.0.11, P-40E (p_40e) extracted static data',
    'sources': {
        'performance': 'artifacts/local-only/p0-baseline/p-40e-performance.blk (gamedata/flightmodels/performance/p-40e.blk)',
        'root': 'artifacts/local-only/p0-baseline/p-40e-root.blk (gamedata/flightmodels/p-40e.blk)',
        'fm_sample': 'artifacts/local-only/samples/p40e_fm.blk (gamedata/flightmodels/fm/p-40e.blk)',
        'gun': 'artifacts/local-only/p0-baseline/gunBrowning50_early.blk (gamedata/weapons/gunbrowning50_early.blk)',
    },
    'performance_table': alt_specs,
    'geometry_mass_engine': {
        'wing_span_m': rgx(fm_text, r'^\s*Span:r=([0-9.]+)', float),
        'wing_area_m2': round(sum(wing_areas), 3),
        'length_m': rgx(fm_text, r'^Length:r=([0-9.]+)', float),
        'empty_mass_kg': rgx(fm_text, r'EmptyMass:r=([0-9.]+)', float),
        'max_internal_fuel_kg': rgx(fm_text, r'MaxFuelMass0:r=([0-9.]+)', float),
        'oil_mass_kg': rgx(fm_text, r'^\s*OilMass:r=([0-9.]+)', float),
        'engine_power_hp': rgx(fm_text, r'^\s*Power:r=([0-9.]+)', float),
        'compressor_rated_altitude_m': rgx(fm_text, r'^\s*Altitude0:r=([0-9.]+)', float),
        'power_at_rated_altitude_hp': rgx(fm_text, r'^\s*Power0:r=([0-9.]+)', float),
        'ceiling_m': rgx(fm_text, r'^\s*Ceiling0:r=([0-9.]+)', float),
        'power_at_ceiling_hp': rgx(fm_text, r'^\s*PowerAtCeiling0:r=([0-9.]+)', float),
        'proven_facts_by_commit': 'P0-02 reference only; values are config inputs, not measured flight outputs',
    },
    'aerodynamics': {
        'cd_min': rgx(fm_text, r'^\s*CdMin:r=([0-9.]+)', float),
        'oswald': rgx(fm_text, r'^\s*OswaldsEfficiencyNumber:r=([0-9.]+)', float),
        'cl0': rgx(fm_text, r'^\s*Cl0:r=([0-9.]+)', float),
        'cl_crit_high': rgx(fm_text, r'^\s*ClCritHigh:r=([0-9.]+)', float),
        'alpha_crit_high_deg': rgx(fm_text, r'^\s*alphaCritHigh:r=([0-9.]+)', float),
        'line_cl_coeff_per_deg': rgx(fm_text, r'^\s*lineClCoeff:r=([0-9.]+)', float),
        'vne_control_kmh': rgx(fm_text, r'^VneControl:r=([0-9.]+)', float),
        'spawn_speed_kmh': rgx(fm_text, r'^SpawnSpeed:r=([0-9.]+)', float),
    },
    'armament': {
        'gun': '6 x 12.7mm M2 Browning (early)',
        'rounds_per_gun': ammo,
        'total_rounds': sum(ammo),
        'shot_freq_per_second': rgx(gun_text.split('bullet{')[0], r'^shotFreq:r=([0-9.]+)', float),
        'max_delta_angle_deg': rgx(gun_text.split('bullet{')[0], r'^maxDeltaAngle:r=([0-9.]+)', float),
        'bullet_speeds_mps': speeds,
        'round_spread_config_per_gun': rgx(root_text, r'^\s*spread:r=([0-9.]+)', float),
    },
    'damage_model_summary': {
        'engine_hp': rgx(root_text.split('armor_engine{')[1].split('}')[0], r'hp:r=([0-9.]+)', float),
        'wing_root_hp': rgx(root_text, r'wing1_l_dm\{[^}]*hp:r=([0-9.]+)', float),
        'aileron_hp': rgx(root_text, r'aileron_l_dm\{[^}]*hp:r=([0-9.]+)', float),
        'elevator_hp': rgx(root_text, r'elevator0_dm\{[^}]*hp:r=([0-9.]+)', float),
        'note': 'Per-subcomponent HP, cut/fire/leak events; native propagation and FM coupling are not in extracted data.',
    },
    'dynamic_runtime_baseline': {
        'status': 'DEFERRED_TO_P1-02',
        'reason': 'P0-02 static authoritative table delivered. Runtime flight trace/mouse-step capture from the elevated offline client requires manual piloting; recorded as first task of P1-02 instead of blocking P0 base selection.',
        'items_pending': ['level speed/accel trace', 'roll/pitch step response', 'sustained/instantaneous turn', 'mouse-aim instructor step', 'stall/spin recovery', 'gun dispersion pattern', 'damage degradation curves'],
    },
}
(ROOT / 'validation/p0/baseline/wt_static_baseline.json').write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding='utf-8')
print(json.dumps(data['performance_table'], indent=0))
print(data['geometry_mass_engine'])
print(data['armament'])
print(data['damage_model_summary'])
