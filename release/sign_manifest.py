#!/usr/bin/env python3
"""Sign the update manifest with an Ed25519 private key (PKCS#8 PEM).

The key comes from the environment variable UPDATE_SIGNING_KEY (the CI secret) or from --key-file.
The signature is Ed25519 over the exact bytes of the manifest file, written as base64 with a final
newline. It is the same as `openssl pkeyutl -sign -rawin -inkey KEY -in latest.json | base64`.
The key itself is never printed; only the public half is, on request (--print-public-key).
"""

from __future__ import annotations

import argparse
import base64
import os
import sys
from pathlib import Path

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

ENV_NAME = "UPDATE_SIGNING_KEY"


def load_private_key(pem: bytes) -> Ed25519PrivateKey:
    try:
        key = serialization.load_pem_private_key(pem, password=None)
    except (ValueError, TypeError):
        # deliberately no details: the exception text may quote the input
        raise SystemExit("FAIL: the signing key is not a readable unencrypted PEM private key") from None
    if not isinstance(key, Ed25519PrivateKey):
        raise SystemExit("FAIL: the signing key is not an Ed25519 key")
    return key


def public_key_b64(key: Ed25519PrivateKey) -> str:
    raw = key.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
    return base64.b64encode(raw).decode("ascii")


def sign(manifest: bytes, key: Ed25519PrivateKey) -> bytes:
    return base64.b64encode(key.sign(manifest)) + b"\n"


def read_key_material(key_file: Path | None) -> bytes:
    if key_file is not None:
        return key_file.read_bytes()
    value = os.environ.get(ENV_NAME, "")
    if not value.strip():
        raise SystemExit(f"FAIL: no signing key: set {ENV_NAME} or pass --key-file")
    # a secret pasted on one line carries literal \n instead of line breaks
    if "\n" not in value.strip() and "\\n" in value:
        value = value.replace("\\n", "\n")
    return value.encode("utf-8")


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("manifest", type=Path, nargs="?", help="file to sign (latest.json)")
    p.add_argument("--output", type=Path, help="signature file (default: <manifest>.sig)")
    p.add_argument("--key-file", type=Path, help=f"PEM file instead of ${ENV_NAME}")
    p.add_argument("--print-public-key", action="store_true", help="print the base64 public key and exit (no signing)")
    args = p.parse_args(argv)
    key = load_private_key(read_key_material(args.key_file))
    if args.print_public_key:
        print(public_key_b64(key))
        return 0
    if args.manifest is None:
        p.error("the manifest to sign is required")
    out = args.output or args.manifest.with_name(args.manifest.name + ".sig")
    out.write_bytes(sign(args.manifest.read_bytes(), key))
    print(f"{out}: signed with public key {public_key_b64(key)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
