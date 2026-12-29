"""Build an offline NOVA Mod API 1 package from an explicit file list. Never execute payloads."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import re
import stat
import sys
import unicodedata

MIB = 1024 * 1024
KINDS = frozenset("player mix auto profiles system launch game dock island settings menu shell widget service".split())
META = {"title": 80, "author": 80, "version": 32, "description": 600}
RESERVED = re.compile(r"(?:con|prn|aux|nul|com\d|lpt\d)(?:\..*)?", re.IGNORECASE)


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def validate(meta):
    require(set(meta) == set(META) | {"api", "id", "kind", "entry"}, "Unexpected or missing manifest fields")
    require(type(meta["api"]) is int and meta["api"] == 1, "Expected API 1")
    for key, limit in META.items():
        s = meta[key]
        require(isinstance(s, str) and 0 < len(s) <= limit and s.strip() and
                not any(unicodedata.category(c) in ("Cc", "Cf", "Cs") for c in s), f"Invalid {key}")
    key = meta["id"]
    require(isinstance(key, str) and len(key) <= 48 and re.fullmatch("[a-z][a-z0-9]*(?:-[a-z0-9]+)*", key)
            and not RESERVED.fullmatch(key), "Invalid mod id")
    require(isinstance(meta["kind"], str) and meta["kind"] in KINDS, "Invalid mod kind")
    entry = meta["entry"]
    require(isinstance(entry, str) and "/" not in entry and entry.lower().endswith((".exe", ".py")), "Invalid entry")


def check_name(name):
    require(isinstance(name, str) and len(name) <= 128, "Invalid filename")
    pieces = name.split("/")
    require(1 <= len(pieces) <= 8, "Too many path levels")
    for s in pieces:
        require(re.fullmatch("[A-Za-z0-9_.-]+", s) and not s.endswith(".") and not RESERVED.fullmatch(s),
                f"Unsafe filename: {name}")
        require(not s.startswith("."), "Do not bundle hidden files")


def package(meta, paths):
    validate(meta)
    require(0 < len(paths) <= 128 and meta["entry"] in paths, "Missing entry file or invalid file count")
    files = {}
    total = 0
    names = set()
    for name, source in sorted(paths.items()):
        check_name(name)
        lower = name.lower()
        require(lower not in names and not any(lower.startswith(n + "/") or n.startswith(lower + "/")
                                                for n in names), "Filename collision under Windows")
        names.add(lower)
        info = source.lstat()
        require(stat.S_ISREG(info.st_mode) and
                not getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT, "Regular files only")
        with source.open("rb") as f:
            data = f.read(24 * MIB + 1 - total)
        total += len(data)
        require(total <= 24 * MIB, "Total payload exceeds 24 MiB")
        require(data or name != meta["entry"], "Empty entry file")
        files[name] = base64.b64encode(data).decode("ascii")
    result = json.dumps(dict(meta, files=files), ensure_ascii=False,
                        separators=(",", ":"), sort_keys=True).encode("utf-8")
    require(len(result) <= 32 * MIB, "Package exceeds 32 MiB")
    return result


def unique(pairs):
    data = {}
    for key, value in pairs:
        require(key not in data, f"Duplicate manifest field: {key}")
        data[key] = value
    return data


def load_manifest(path):
    meta = json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=unique)
    require(isinstance(meta, dict), "Expected a manifest object")
    files = meta.pop("files", [])
    require(isinstance(files, list) and 0 < len(files) <= 128, "Expected files list")
    paths = {}
    root = path.parent.resolve()
    for name in files:
        check_name(name)
        require(name not in paths, "Duplicate filename")
        source = root / name
        require(source.resolve(strict=True) == source, f"Symbolic links not allowed: {name}")
        paths[name] = source
    return meta, paths


def save(meta, files, output):
    data = package(meta, files)
    output.mkdir(parents=True, exist_ok=True)
    target = output / (meta["id"] + ".novamod")
    with target.open("xb") as f:
        f.write(data)
    print(f"{target.name}  {len(data):,} B  sha256={hashlib.sha256(data).hexdigest()}")


def catalog(executable, output):
    definitions = json.loads((Path(__file__).parent / "rust/catalog.json").read_text(encoding="utf-8"))
    for entry in definitions:
        meta = {"api": 1, "author": "NOVA", "version": "1.0.0", "entry": "mod.exe", **entry}
        save(meta, {"mod.exe": executable}, output)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    group = p.add_mutually_exclusive_group(required=True)
    group.add_argument("--manifest", type=Path, help="Path to the source manifest.json")
    group.add_argument("--catalog", type=Path, help="Path to compiled nova-examples.exe")
    p.add_argument("--out", type=Path, default=Path("dist"))
    args = p.parse_args()
    try:
        if args.catalog:
            catalog(args.catalog, args.out)
        else:
            save(*load_manifest(args.manifest), args.out)
    except (OSError, ValueError, TypeError) as e:
        sys.exit(f"ERROR: {e}")


if __name__ == "__main__":
    main()
