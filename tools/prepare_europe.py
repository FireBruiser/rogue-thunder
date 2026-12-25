"""Extract the campaign chart's geographic vectors. Run from the repository root.

Pass a directory with ne_50m_{land,lakes,rivers_lake_centerlines}.geojson from
https://github.com/nvkelso/natural-earth-vector/tree/master/geojson
Made with Natural Earth. https://www.naturalearthdata.com/about/terms-of-use/
The game uses the checked-in extract and does not need Python or a connection.
"""
import json
import sys
from pathlib import Path


def clip(points, axis, limit, sign):
    if not points:
        return []
    out = []
    a = points[-1]
    for b in points:
        inside = sign * (b[axis] - limit) >= 0
        if inside != (sign * (a[axis] - limit) >= 0):
            t = (limit - a[axis]) / (b[axis] - a[axis])
            out.append([p + (q - p) * t for p, q in zip(a, b)])
        if inside:
            out.append(b)
        a = b
    return out


def paths(directory):
    for kind, layer in [('L', 'land'), ('W', 'lakes'), ('R', 'rivers_lake_centerlines')]:
        geo = json.loads((directory / f'ne_50m_{layer}.geojson').read_bytes())
        for feature in geo['features']:
            shape = feature['geometry']
            rings = shape['coordinates']
            if shape['type'] == 'MultiPolygon':
                rings = [ring for poly in rings for ring in poly]
            for ring in rings:
                # Overscan the game's [-22,30] x [31.6,59.6] view by at least 1 degree.
                if kind != 'R':
                    for side in [(0, -24, 1), (0, 32, -1), (1, 30, 1), (1, 61, -1)]:
                        ring = clip(ring, *side)
                elif not any(-24 <= x <= 32 and 30 <= y <= 61 for x, y in ring):
                    continue
                if len(ring) >= (2 if kind == 'R' else 3):
                    yield kind + ' ' + ' '.join(f'{x:.3f},{y:.3f}' for x, y in ring)


if __name__ == '__main__':
    Path('game/src/europe.geo').write_text(
        '\n'.join(paths(Path(sys.argv[1]))) + '\n', encoding='ascii', newline='\n'
    )
