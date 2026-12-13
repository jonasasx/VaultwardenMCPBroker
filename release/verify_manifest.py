#!/usr/bin/env python3
"""Verify an update manifest (latest.json) and, optionally, the files it describes.

This is the reference implementation of the check that the updater (the Rust client) performs.
The order of the steps matters and is the same in every implementation:

 1. the signature is checked over the exact bytes of the manifest, before anything is parsed;
 2. the manifest is parsed as strict UTF-8 JSON and validated against schema 1;
 3. freshness: `released_at` is not in the future, `expires_at` has not passed (freeze protection);
 4. version policy: a manifest older than the installed version is rejected (rollback protection),
    an installed version below `min_version` is reported as a forced update;
 5. files: SHA-256 and size of each downloaded file are compared with the manifest entry.

Exit codes: 0 - everything checked passed, 1 - verification failed, 2 - bad usage.
The only dependency outside the standard library is `cryptography` (Ed25519).
"""

from __future__ import annotations

import argparse
import base64
import binascii
import hashlib
import json
import re
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

SCHEMA = 1
MAX_MANIFEST_BYTES = 1024 * 1024
CLOCK_SKEW = timedelta(minutes=10)
OS_NAMES = ("windows", "linux", "macos")
ARCH_NAMES = ("x86_64", "aarch64")

RELEASE_DIR = Path(__file__).resolve().parent
DEFAULT_KEYS_FILE = RELEASE_DIR / "update-public-keys.json"
DEFAULT_KEY_FILE = RELEASE_DIR / "update-public.key"

_VERSION_RE = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$")
_TIME_RE = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.(\d{1,9}))?(Z|[+-]\d{2}:\d{2})$")
_SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
_NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,200}$")


class VerificationError(Exception):
    """The manifest or a file does not pass the check. The message is safe to show to the user."""


# ---------------------------------------------------------------- keys and signature


def _decode_key(text: str, where: str) -> bytes:
    try:
        raw = base64.b64decode(text.strip(), validate=True)
    except (binascii.Error, ValueError) as err:
        raise VerificationError(f"{where}: public key is not valid base64") from err
    if len(raw) != 32:
        raise VerificationError(f"{where}: public key must be 32 bytes, got {len(raw)}")
    return raw


def load_keys(keys_file: Path | None = None, key_file: Path | None = None) -> list[tuple[str, bytes]]:
    """Trusted public keys as (id, 32 bytes).

    `update-public-keys.json` lists every key a manifest may be signed with (several during a key
    rotation). `update-public.key` holds a single key (base64 of the 32 raw bytes).
    An explicit `key_file` wins; otherwise the key list is used, and the single key file is the fallback.
    """
    if key_file is not None:
        return [(key_file.name, _decode_key(key_file.read_text(encoding="utf-8"), str(key_file)))]
    path = keys_file or DEFAULT_KEYS_FILE
    if path.exists():
        try:
            doc = json.loads(path.read_text(encoding="utf-8"))
            entries = doc["keys"]
            keys = [(str(e["id"]), _decode_key(e["public_key"], f"{path}:{e['id']}")) for e in entries]
        except (KeyError, TypeError, ValueError) as err:
            raise VerificationError(f"{path}: malformed key list: {err}") from err
        if not keys:
            raise VerificationError(f"{path}: key list is empty")
        return keys
    if keys_file is None and DEFAULT_KEY_FILE.exists():
        return load_keys(key_file=DEFAULT_KEY_FILE)
    raise VerificationError(f"no trusted public keys found ({path})")


def parse_signature(raw: bytes) -> bytes:
    """A signature file holds 64 raw bytes or their base64 form (with an optional trailing newline)."""
    if len(raw) == 64:
        return raw
    try:
        sig = base64.b64decode(raw.strip(), validate=True)
    except (binascii.Error, ValueError) as err:
        raise VerificationError("signature is neither 64 raw bytes nor base64") from err
    if len(sig) != 64:
        raise VerificationError(f"signature must be 64 bytes, got {len(sig)}")
    return sig


def verify_signature(manifest: bytes, signature: bytes, keys: list[tuple[str, bytes]]) -> str:
    """Return the id of the key that signed the manifest bytes, or raise."""
    sig = parse_signature(signature)
    for key_id, raw in keys:
        try:
            Ed25519PublicKey.from_public_bytes(raw).verify(sig, manifest)
            return key_id
        except InvalidSignature:
            continue
    raise VerificationError("signature does not match any trusted key")


# ---------------------------------------------------------------- schema


def parse_version(text: Any, where: str = "version") -> tuple:
    """Semantic-version precedence key: releases sort above their own pre-releases."""
    if not isinstance(text, str):
        raise VerificationError(f"{where}: must be a string")
    m = _VERSION_RE.match(text)
    if not m:
        raise VerificationError(f"{where}: {text!r} is not a version x.y.z")
    core = (int(m[1]), int(m[2]), int(m[3]))
    if m[4] is None:
        return core, (1,)
    ids = tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in m[4].split("."))
    return core, (0, ids)


def parse_time(text: Any, where: str) -> datetime:
    if not isinstance(text, str):
        raise VerificationError(f"{where}: must be a string")
    m = _TIME_RE.match(text)
    if not m:
        raise VerificationError(f"{where}: {text!r} is not an RFC 3339 timestamp with a time zone")
    base = text[:19]
    zone = "+00:00" if m[2] == "Z" else m[2]
    frac = (m[1] or "")[:6].ljust(6, "0") if m[1] else ""
    try:
        return datetime.fromisoformat(f"{base}{'.' + frac if frac else ''}{zone}")
    except ValueError as err:
        raise VerificationError(f"{where}: {text!r} is not a valid timestamp") from err


def _require(cond: bool, message: str) -> None:
    if not cond:
        raise VerificationError(message)


def validate_schema(doc: Any) -> None:
    """Structural checks of manifest schema 1. Unknown fields are ignored (forward compatibility)."""
    _require(isinstance(doc, dict), "manifest must be a JSON object")
    _require(doc.get("schema") == SCHEMA and not isinstance(doc.get("schema"), bool), f"unsupported schema (want {SCHEMA})")
    version = parse_version(doc.get("version"))
    parse_time(doc.get("released_at"), "released_at")
    parse_time(doc.get("expires_at"), "expires_at")
    _require(parse_time(doc["expires_at"], "expires_at") > parse_time(doc["released_at"], "released_at"), "expires_at must be after released_at")
    if "min_version" in doc and doc["min_version"] is not None:
        _require(parse_version(doc["min_version"], "min_version") <= version, "min_version is above version")
    if "notes" in doc:
        _require(isinstance(doc["notes"], str), "notes must be a string")
    assets = doc.get("assets")
    _require(isinstance(assets, list) and assets, "assets must be a non-empty list")
    seen: set[tuple[str, str]] = set()
    for i, a in enumerate(assets):
        w = f"assets[{i}]"
        _require(isinstance(a, dict), f"{w} must be an object")
        _require(a.get("os") in OS_NAMES, f"{w}.os must be one of {OS_NAMES}")
        _require(a.get("arch") in ARCH_NAMES, f"{w}.arch must be one of {ARCH_NAMES}")
        name = a.get("name")
        _require(isinstance(name, str) and _NAME_RE.match(name) is not None, f"{w}.name is not a plain file name")
        url = a.get("url")
        _require(isinstance(url, str) and url.startswith("https://"), f"{w}.url must be an https URL")
        _require(url.rsplit("/", 1)[-1] == name and "?" not in url and "#" not in url, f"{w}.url must end with the file name")
        _require(isinstance(a.get("sha256"), str) and _SHA256_RE.match(a["sha256"]) is not None, f"{w}.sha256 must be 64 lowercase hex digits")
        size = a.get("size")
        _require(isinstance(size, int) and not isinstance(size, bool) and size > 0, f"{w}.size must be a positive integer")
        key = (a["os"], a["arch"])
        _require(key not in seen, f"{w}: duplicate asset for {key[0]}/{key[1]}")
        seen.add(key)


# ---------------------------------------------------------------- full check


def check_manifest(
    manifest: bytes,
    signature: bytes,
    keys: list[tuple[str, bytes]],
    *,
    now: datetime | None = None,
    installed_version: str | None = None,
    allow_downgrade: bool = False,
    ignore_expiry: bool = False,
) -> dict:
    """Steps 1-4. Returns the parsed manifest plus the verdict; raises VerificationError."""
    now = now or datetime.now(timezone.utc)
    _require(len(manifest) <= MAX_MANIFEST_BYTES, "manifest is too large")
    key_id = verify_signature(manifest, signature, keys)
    try:
        doc = json.loads(manifest.decode("utf-8"))
    except (UnicodeDecodeError, ValueError) as err:
        raise VerificationError(f"manifest is not valid UTF-8 JSON: {err}") from err
    validate_schema(doc)
    if parse_time(doc["released_at"], "released_at") > now + CLOCK_SKEW:
        raise VerificationError("manifest is dated in the future (check the clock)")
    if not ignore_expiry and parse_time(doc["expires_at"], "expires_at") <= now:
        raise VerificationError(f"manifest expired at {doc['expires_at']}: it may be a replayed old manifest")
    version = parse_version(doc["version"])
    update_available = forced = False
    if installed_version is not None:
        installed = parse_version(installed_version, "installed version")
        if version < installed and not allow_downgrade:
            raise VerificationError(f"manifest version {doc['version']} is older than the installed {installed_version} (rollback)")
        update_available = version > installed
        if doc.get("min_version") is not None:
            forced = installed < parse_version(doc["min_version"], "min_version")
    return {"manifest": doc, "key_id": key_id, "update_available": update_available, "forced": forced}


def find_asset(doc: dict, os_name: str, arch: str) -> dict:
    for a in doc["assets"]:
        if a["os"] == os_name and a["arch"] == arch:
            return a
    raise VerificationError(f"manifest has no asset for {os_name}/{arch}")


def check_file(asset: dict, path: Path) -> None:
    """Compare a downloaded file with its manifest entry (size first: cheap, then SHA-256)."""
    try:
        size = path.stat().st_size
    except OSError as err:
        raise VerificationError(f"{asset['name']}: file not readable: {err}") from err
    if size != asset["size"]:
        raise VerificationError(f"{asset['name']}: size {size} differs from the manifest ({asset['size']})")
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    if digest.hexdigest() != asset["sha256"]:
        raise VerificationError(f"{asset['name']}: SHA-256 differs from the manifest")


# ---------------------------------------------------------------- command line


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("manifest", type=Path, help="path to latest.json")
    p.add_argument("--signature", type=Path, help="signature file (default: <manifest>.sig)")
    p.add_argument("--keys", type=Path, help=f"trusted key list (default: {DEFAULT_KEYS_FILE.name} next to this script)")
    p.add_argument("--public-key", type=Path, help="a single base64 public key file instead of the key list")
    p.add_argument("--assets-dir", type=Path, help="directory with the release files: every asset in the manifest must be there and match")
    p.add_argument("--file", type=Path, help="one downloaded file to check; needs --os and --arch")
    p.add_argument("--os", choices=OS_NAMES)
    p.add_argument("--arch", choices=ARCH_NAMES)
    p.add_argument("--installed-version", help="installed version: enables the rollback and forced-update verdicts")
    p.add_argument("--allow-downgrade", action="store_true", help="accept a manifest older than the installed version")
    p.add_argument("--ignore-expiry", action="store_true", help="skip the expiry check (only to refresh an expired manifest)")
    args = p.parse_args(argv)
    if args.file and not (args.os and args.arch):
        p.error("--file needs --os and --arch")
    try:
        keys = load_keys(args.keys, args.public_key)
        sig_path = args.signature or args.manifest.with_name(args.manifest.name + ".sig")
        result = check_manifest(
            args.manifest.read_bytes(),
            sig_path.read_bytes(),
            keys,
            installed_version=args.installed_version,
            allow_downgrade=args.allow_downgrade,
            ignore_expiry=args.ignore_expiry,
        )
        doc = result["manifest"]
        if args.assets_dir:
            for a in doc["assets"]:
                check_file(a, args.assets_dir / a["name"])
        if args.file:
            check_file(find_asset(doc, args.os, args.arch), args.file)
    except (VerificationError, OSError) as err:
        print(f"FAIL: {err}", file=sys.stderr)
        return 1
    print(
        json.dumps(
            {
                "ok": True,
                "version": doc["version"],
                "key_id": result["key_id"],
                "expires_at": doc["expires_at"],
                "update_available": result["update_available"],
                "forced": result["forced"],
                "assets": len(doc["assets"]),
            }
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
