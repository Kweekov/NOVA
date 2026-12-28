"""Run NOVA's off-screen synthetic GPU scenes and compare every RGBA pixel."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
from PIL import Image

SCENES = ('overview', 'hidden', 'music', 'mixer', 'launcher', 'settings', 'games', 'widgets', 'squares')

def read(path):
    with Image.open(path) as im:
        if im.mode != 'RGBA' or im.size != (1440, 900):
            raise ValueError(f'Unexpected image {path.name} {im.mode} {im.size}')
        return im.tobytes()

def bbox(changes):
    if not changes:
        return None
    x = [i % 1440 for i in changes]
    y = [i // 1440 for i in changes]
    return [min(x), min(y), max(x)+1, max(y)+1]

def diff(ref, new):
    # Compare underlying decoded pixels, including alpha, with no masks.
    result = dict(changed=0, max_delta=0, bbox=None, over2=0, bbox_over2=None,
                  sha256_rgba=hashlib.sha256(new).hexdigest())
    if ref == new:
        return result
    changes = [i for i, (a, b) in enumerate(zip(memoryview(ref).cast('I'), memoryview(new).cast('I'))) if a != b]
    deltas = [max(abs(ref[4*i+k]-new[4*i+k]) for k in range(4)) for i in changes]
    over = [i for i,d in zip(changes,deltas) if d>2]
    result.update(changed=len(changes), max_delta=max(deltas), bbox=bbox(changes),
                  over2=len(over), bbox_over2=bbox(over))
    return result

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe', type=Path)
    parser.add_argument('out', type=Path, help='Fresh empty output directory')
    parser.add_argument('--ref', type=Path, default=Path(__file__).parent/'baseline2')
    parser.add_argument('--also', type=Path, help='Second exact reference for animated UI')
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    ref = args.ref.resolve(strict=True)
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        parser.error('Output directory must be empty')
    with (out / 'error.log').open('wb') as log:
        subprocess.run([str(exe), '--gpu-demo'], cwd=out, check=True, timeout=90,
                       stdout=log, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW)
    scenes = {}
    for scene in SCENES:
        f = scene + '.png'
        new = read(out/f)
        record = diff(read(ref/f), new)
        if args.also and record['changed']:
            alt = diff(read(args.also/f), new)
            if (alt['over2'],alt['changed']) < (record['over2'],record['changed']):
                alt['changed_vs_primary'] = record['changed']
                alt['reference'] = args.also.name
                record = alt
        scenes[scene] = record
        print(f"{scene:10}  changed={record['changed']}  max={record['max_delta']}  over2={record['over2']}  bbox_over2={record['bbox_over2']}")
    total = sum(v['changed'] for v in scenes.values())
    data = dict(exe_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(), scenes=scenes, changed=total,
                over2=sum(v['over2'] for v in scenes.values()),pixels=len(scenes)*1440*900)
    (out/'comparison.json').write_text(json.dumps(data, indent=2)+'\n', encoding='utf-8')
    print(f"Changed RGBA pixels: {total} / {data['pixels']}, over 2/255: {data['over2']}")
    return int(total > 0)

if __name__ == '__main__':
    raise SystemExit(main())
