#!/usr/bin/env python3
"""Build the update manifest latest.json from the release artifacts.

Artifact file names are `<BIN_NAME>-<os>-<arch>[.exe]`, where os is windows|linux|macos and arch is
x64|arm64 (the manifest uses x86_64|aarch64). Platforms without an artifact are simply left out,
so a partial build (a platform that failed) still gives a valid manifest; `--require` makes the
absence of a platform an error.

Two modes:
  new      make_manifest.py --artifacts-dir DIR --bin-name NAME --version X.Y.Z --base-url URL --output FILE
  refresh  make_manifest.py --refresh latest.json --output FILE
           keeps version, assets and notes of an existing manifest and only moves `expires_at`.
           The result must be signed again.

The output is written with LF line endings and a final newline; the signature covers exactly these bytes.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

from verify_manifest import VerificationError, parse_time, parse_version, validate_schema

ARCH_MAP = {"x64": "x86_64", "arm64": "aarch64"}
DEFAULT_EXPIRES_DAYS = 90
MAX_NOTES = 2000


def rfc3339(moment: datetime) -> str:
    return moment.astimezone(timezone.utc).replace(microsecond=0).strftime("%Y-%m-%dT%H:%M:%SZ")


def sha256_of(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def collect_assets(artifacts_dir: Path, bin_name: str, base_url: str) -> list[dict]:
    pattern = re.compile(rf"^{re.escape(bin_name)}-(windows|linux|macos)-(x64|arm64)(\.exe)?$")
    assets = []
    for path in sorted(artifacts_dir.iterdir()):
        m = pattern.match(path.name)
        if not m or not path.is_file():
            continue
        os_name, arch, ext = m[1], m[2], m[3]
        if (os_name == "windows") != (ext == ".exe"):
            raise VerificationError(f"{path.name}: only Windows artifacts carry the .exe extension")
        assets.append(
            {
                "os": os_name,
                "arch": ARCH_MAP[arch],
                "name": path.name,
                "url": f"{base_url.rstrip('/')}/{path.name}",
                "sha256": sha256_of(path),
                "size": path.stat().st_size,
            }
        )
    assets.sort(key=lambda a: (a["os"], a["arch"]))
    return assets


def build_new(args: argparse.Namespace, now: datetime) -> dict:
    parse_version(args.version)
    notes = args.notes_file.read_text(encoding="utf-8").strip() if args.notes_file else ""
    if len(notes) > MAX_NOTES:
        notes = notes[: MAX_NOTES - 1].rstrip() + "…"
    doc: dict = {
        "schema": 1,
        "version": args.version,
        "released_at": rfc3339(parse_time(args.released_at, "--released-at") if args.released_at else now),
        "expires_at": "",
    }
    if args.min_version:
        doc["min_version"] = args.min_version
    doc["notes"] = notes
    doc["assets"] = collect_assets(args.artifacts_dir, args.bin_name, args.base_url)
    present = {f"{a['os']}-{a['arch']}" for a in doc["assets"]}
    for need in args.require or []:
        if need not in present:
            raise VerificationError(f"required platform {need} has no artifact (found: {sorted(present) or 'none'})")
    released = parse_time(doc["released_at"], "released_at")
    doc["expires_at"] = rfc3339(released + timedelta(days=args.expires_days))
    return doc


def build_refresh(args: argparse.Namespace, now: datetime) -> dict:
    doc = json.loads(args.refresh.read_text(encoding="utf-8"))
    validate_schema(doc)
    doc["expires_at"] = rfc3339(now + timedelta(days=args.expires_days))
    return doc


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--artifacts-dir", type=Path)
    p.add_argument("--bin-name")
    p.add_argument("--version")
    p.add_argument("--base-url", help="directory URL the artifacts are downloaded from, e.g. .../releases/download/v1.2.3")
    p.add_argument("--notes-file", type=Path)
    p.add_argument("--min-version", help="installed versions below this are updated without asking")
    p.add_argument("--expires-days", type=int, default=DEFAULT_EXPIRES_DAYS)
    p.add_argument("--released-at", help="RFC 3339; default: now (tests and reproducible rebuilds)")
    p.add_argument("--require", action="append", metavar="OS-ARCH", help="e.g. windows-x86_64; repeatable")
    p.add_argument("--refresh", type=Path, help="existing manifest whose expiry is moved")
    args = p.parse_args(argv)
    now = datetime.now(timezone.utc)
    try:
        if args.expires_days < 1:
            raise VerificationError("--expires-days must be at least 1")
        if args.refresh:
            doc = build_refresh(args, now)
        else:
            for name in ("artifacts_dir", "bin_name", "version", "base_url"):
                if getattr(args, name) is None:
                    p.error(f"--{name.replace('_', '-')} is required")
            doc = build_new(args, now)
        validate_schema(doc)
    except (VerificationError, OSError, ValueError) as err:
        print(f"FAIL: {err}", file=sys.stderr)
        return 1
    data = (json.dumps(doc, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    args.output.write_bytes(data)
    print(f"{args.output}: version {doc['version']}, {len(doc['assets'])} assets, expires {doc['expires_at']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
