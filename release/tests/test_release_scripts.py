"""Tests of make_manifest.py, sign_manifest.py and verify_manifest.py.

Run from the repository root:  python -m unittest discover -s release/tests -v
All keys are generated here; the real release key is never used.
"""

import base64
import contextlib
import copy
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path

RELEASE_DIR = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RELEASE_DIR))

from cryptography.hazmat.primitives import serialization  # noqa: E402
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey  # noqa: E402

import make_manifest  # noqa: E402
import sign_manifest  # noqa: E402
import verify_manifest as vm  # noqa: E402

BIN = "tool"
BASE_URL = "https://github.com/acme/tool/releases/download/v1.2.3"


def new_key():
    return Ed25519PrivateKey.generate()


def pem(key):
    return key.private_bytes(
        serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()
    )


def keys_of(*privs):
    return [(f"k{i}", p.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)) for i, p in enumerate(privs)]


class Fixture(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.dir = Path(self._tmp.name)
        self.art = self.dir / "dist"
        self.art.mkdir()
        (self.art / f"{BIN}-windows-x64.exe").write_bytes(b"MZ windows build " * 50)
        (self.art / f"{BIN}-linux-x64").write_bytes(b"ELF linux build " * 40)
        (self.art / f"{BIN}-macos-arm64").write_bytes(b"MACHO arm build " * 30)
        (self.art / "SHA256SUMS").write_text("ignored: not an artifact\n")
        self.key = new_key()

    def make(self, **over):
        """Build and sign a manifest; return (manifest bytes, signature bytes, parsed dict)."""
        out = self.dir / "latest.json"
        argv = [
            "--artifacts-dir", str(self.art), "--bin-name", BIN, "--version", "1.2.3",
            "--base-url", BASE_URL, "--output", str(out),
        ]
        for k, v in over.items():
            argv += [f"--{k.replace('_', '-')}", str(v)]
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(make_manifest.main(argv), 0)
        data = out.read_bytes()
        return data, sign_manifest.sign(data, self.key), json.loads(data)

    def resign(self, doc, key=None):
        data = (json.dumps(doc, indent=2) + "\n").encode()
        return data, sign_manifest.sign(data, key or self.key)

    def check(self, data, sig, *keys, **kw):
        return vm.check_manifest(data, sig, keys[0] if keys else keys_of(self.key), **kw)


class ManifestContent(Fixture):
    def test_assets_and_fields(self):
        _, _, doc = self.make(notes_file=self._notes("Fixed things."))
        self.assertEqual(doc["schema"], 1)
        self.assertEqual(doc["version"], "1.2.3")
        self.assertEqual(doc["notes"], "Fixed things.")
        platforms = [(a["os"], a["arch"], a["name"]) for a in doc["assets"]]
        self.assertEqual(
            platforms,
            [("linux", "x86_64", "tool-linux-x64"), ("macos", "aarch64", "tool-macos-arm64"), ("windows", "x86_64", "tool-windows-x64.exe")],
        )
        win = doc["assets"][2]
        self.assertEqual(win["url"], f"{BASE_URL}/tool-windows-x64.exe")
        self.assertEqual(win["size"], len(b"MZ windows build " * 50))
        released = vm.parse_time(doc["released_at"], "r")
        expires = vm.parse_time(doc["expires_at"], "e")
        self.assertEqual(expires - released, timedelta(days=90))

    def _notes(self, text):
        p = self.dir / "notes.txt"
        p.write_text(text, encoding="utf-8")
        return p

    def test_require_missing_platform_fails(self):
        out = self.dir / "x.json"
        with contextlib.redirect_stderr(io.StringIO()):
            rc = make_manifest.main(
                ["--artifacts-dir", str(self.art), "--bin-name", BIN, "--version", "1.2.3", "--base-url", BASE_URL,
                 "--output", str(out), "--require", "macos-x86_64"]
            )
        self.assertEqual(rc, 1)
        self.assertFalse(out.exists())

    def test_other_binary_names_are_ignored(self):
        (self.art / "other-linux-x64").write_bytes(b"x")
        _, _, doc = self.make()
        self.assertNotIn("other-linux-x64", [a["name"] for a in doc["assets"]])

    def test_exe_on_non_windows_artifact_rejected(self):
        (self.art / f"{BIN}-linux-arm64.exe").write_bytes(b"x")  # .exe only exists for Windows
        with contextlib.redirect_stderr(io.StringIO()):
            rc = make_manifest.main(
                ["--artifacts-dir", str(self.art), "--bin-name", BIN, "--version", "1.2.3", "--base-url", BASE_URL,
                 "--output", str(self.dir / "x.json")]
            )
        self.assertEqual(rc, 1)

    def test_refresh_keeps_assets_and_moves_expiry(self):
        data, _, doc = self.make(released_at="2026-01-01T00:00:00Z")
        old = self.dir / "latest.json"
        out = self.dir / "refreshed.json"
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(make_manifest.main(["--refresh", str(old), "--output", str(out), "--expires-days", "30"]), 0)
        new = json.loads(out.read_text())
        self.assertEqual(new["assets"], doc["assets"])
        self.assertEqual(new["released_at"], doc["released_at"])
        self.assertEqual(new["version"], doc["version"])
        self.assertGreater(vm.parse_time(new["expires_at"], "e"), datetime.now(timezone.utc) + timedelta(days=29))


class Verification(Fixture):
    def test_valid(self):
        data, sig, _ = self.make()
        r = self.check(data, sig)
        self.assertEqual(r["manifest"]["version"], "1.2.3")
        self.assertEqual(r["key_id"], "k0")
        self.assertFalse(r["update_available"])

    def test_valid_with_files(self):
        data, sig, doc = self.make()
        r = self.check(data, sig)
        for a in r["manifest"]["assets"]:
            vm.check_file(a, self.art / a["name"])

    def test_tampered_file_detected(self):
        data, sig, doc = self.make()
        target = self.art / "tool-windows-x64.exe"
        target.write_bytes(target.read_bytes()[:-1] + b"!")  # same size, other content
        asset = vm.find_asset(doc, "windows", "x86_64")
        with self.assertRaisesRegex(vm.VerificationError, "SHA-256"):
            vm.check_file(asset, target)

    def test_truncated_file_detected(self):
        _, _, doc = self.make()
        target = self.art / "tool-windows-x64.exe"
        target.write_bytes(target.read_bytes()[:-5])
        with self.assertRaisesRegex(vm.VerificationError, "size"):
            vm.check_file(vm.find_asset(doc, "windows", "x86_64"), target)

    def test_missing_file_detected(self):
        _, _, doc = self.make()
        with self.assertRaisesRegex(vm.VerificationError, "not readable"):
            vm.check_file(vm.find_asset(doc, "windows", "x86_64"), self.art / "nope")

    def test_tampered_manifest_bytes(self):
        data, sig, _ = self.make()
        evil = data.replace(b"tool-windows-x64.exe", b"evil-windows-x64.exe", 1)
        self.assertNotEqual(evil, data)
        with self.assertRaisesRegex(vm.VerificationError, "signature"):
            self.check(evil, sig)

    def test_foreign_key(self):
        data, _, _ = self.make()
        foreign = sign_manifest.sign(data, new_key())
        with self.assertRaisesRegex(vm.VerificationError, "signature"):
            self.check(data, foreign)

    def test_signature_garbage(self):
        data, _, _ = self.make()
        for bad in (b"", b"not base64 !!", b"AAAA", base64.b64encode(b"x" * 63)):
            with self.assertRaises(vm.VerificationError):
                self.check(data, bad)

    def test_raw_64_byte_signature_accepted(self):
        data, sig, _ = self.make()
        raw = base64.b64decode(sig)
        self.assertEqual(self.check(data, raw)["manifest"]["version"], "1.2.3")

    def test_key_rotation_two_keys(self):
        new, old = new_key(), self.key
        data, sig, _ = self.make()
        trusted = keys_of(new, old)
        self.assertEqual(self.check(data, sig, trusted)["key_id"], "k1")
        # a manifest signed by the new key passes against the same list
        sig_new = sign_manifest.sign(data, new)
        self.assertEqual(self.check(data, sig_new, trusted)["key_id"], "k0")
        # after the old key is retired, a manifest signed by it is refused
        with self.assertRaisesRegex(vm.VerificationError, "signature"):
            self.check(data, sig, keys_of(new))

    def test_expired(self):
        data, sig, _ = self.make(released_at="2026-01-01T00:00:00Z", expires_days=10)
        now = datetime(2026, 2, 1, tzinfo=timezone.utc)
        with self.assertRaisesRegex(vm.VerificationError, "expired"):
            self.check(data, sig, now=now)
        # inside the validity window it passes
        self.check(data, sig, now=datetime(2026, 1, 5, tzinfo=timezone.utc))
        # a refresh may read an expired manifest on purpose
        self.check(data, sig, now=now, ignore_expiry=True)

    def test_released_in_the_future(self):
        future = (datetime.now(timezone.utc) + timedelta(days=2)).strftime("%Y-%m-%dT%H:%M:%SZ")
        data, sig, _ = self.make(released_at=future)
        with self.assertRaisesRegex(vm.VerificationError, "future"):
            self.check(data, sig)

    def test_downgrade_rejected(self):
        data, sig, _ = self.make()
        with self.assertRaisesRegex(vm.VerificationError, "rollback"):
            self.check(data, sig, installed_version="1.3.0")
        self.check(data, sig, installed_version="1.3.0", allow_downgrade=True)

    def test_update_available_and_forced(self):
        data, sig, _ = self.make(min_version="1.2.0")
        r = self.check(data, sig, installed_version="1.1.9")
        self.assertTrue(r["update_available"])
        self.assertTrue(r["forced"])
        r = self.check(data, sig, installed_version="1.2.0")
        self.assertTrue(r["update_available"])
        self.assertFalse(r["forced"])
        r = self.check(data, sig, installed_version="1.2.3")
        self.assertFalse(r["update_available"])

    def test_prerelease_precedence(self):
        self.assertLess(vm.parse_version("1.2.3-rc.1"), vm.parse_version("1.2.3"))
        self.assertLess(vm.parse_version("1.2.3-rc.2"), vm.parse_version("1.2.3-rc.10"))
        self.assertLess(vm.parse_version("1.2.9"), vm.parse_version("1.10.0"))

    def test_bad_schema(self):
        _, _, good = self.make()
        mutations = {
            "schema 2": lambda d: d.update(schema=2),
            "schema missing": lambda d: d.pop("schema"),
            "schema true": lambda d: d.update(schema=True),
            "version not semver": lambda d: d.update(version="1.2"),
            "version leading zero": lambda d: d.update(version="01.2.3"),
            "released_at no zone": lambda d: d.update(released_at="2026-01-01T00:00:00"),
            "expires before release": lambda d: d.update(expires_at="2000-01-01T00:00:00Z"),
            "min_version above version": lambda d: d.update(min_version="9.0.0"),
            "assets empty": lambda d: d.update(assets=[]),
            "assets not list": lambda d: d.update(assets={}),
            "bad os": lambda d: d["assets"][0].update(os="plan9"),
            "bad arch": lambda d: d["assets"][0].update(arch="riscv"),
            "name with slash": lambda d: d["assets"][0].update(name="../evil"),
            "url http": lambda d: d["assets"][0].update(url="http://example.com/" + d["assets"][0]["name"]),
            "url other file": lambda d: d["assets"][0].update(url=BASE_URL + "/other"),
            "sha uppercase": lambda d: d["assets"][0].update(sha256=d["assets"][0]["sha256"].upper()),
            "sha short": lambda d: d["assets"][0].update(sha256="abcd"),
            "size zero": lambda d: d["assets"][0].update(size=0),
            "size string": lambda d: d["assets"][0].update(size="12"),
            "duplicate platform": lambda d: d["assets"].append(copy.deepcopy(d["assets"][0])),
            "notes not string": lambda d: d.update(notes=5),
        }
        for label, mutate in mutations.items():
            doc = copy.deepcopy(good)
            mutate(doc)
            data, sig = self.resign(doc)  # correctly signed, but the content is wrong
            with self.subTest(label), self.assertRaises(vm.VerificationError):
                self.check(data, sig)

    def test_not_json_and_not_object(self):
        for raw in (b"\xff\xfe not utf8", b"{not json", b"[]", b"null"):
            sig = sign_manifest.sign(raw, self.key)
            with self.subTest(raw), self.assertRaises(vm.VerificationError):
                self.check(raw, sig)

    def test_oversized_manifest(self):
        raw = b" " * (vm.MAX_MANIFEST_BYTES + 1)
        with self.assertRaisesRegex(vm.VerificationError, "large"):
            self.check(raw, sign_manifest.sign(raw, self.key))


class Cli(Fixture):
    def run_py(self, script, *args, env=None):
        full_env = {k: v for k, v in os.environ.items() if k != "UPDATE_SIGNING_KEY"}
        full_env.update(env or {})
        return subprocess.run([sys.executable, str(RELEASE_DIR / script), *args], capture_output=True, text=True, env=full_env)

    def test_end_to_end_cli(self):
        key_path = self.dir / "key.pem"
        key_path.write_bytes(pem(self.key))
        pub_path = self.dir / "pub.key"
        pub = self.run_py("sign_manifest.py", "--key-file", str(key_path), "--print-public-key")
        self.assertEqual(pub.returncode, 0, pub.stderr)
        pub_path.write_text(pub.stdout)
        manifest = self.dir / "latest.json"
        r = self.run_py("make_manifest.py", "--artifacts-dir", str(self.art), "--bin-name", BIN, "--version", "1.2.3",
                        "--base-url", BASE_URL, "--output", str(manifest), "--require", "windows-x86_64")
        self.assertEqual(r.returncode, 0, r.stderr)
        r = self.run_py("sign_manifest.py", str(manifest), "--key-file", str(key_path))
        self.assertEqual(r.returncode, 0, r.stderr)
        ok = self.run_py("verify_manifest.py", str(manifest), "--public-key", str(pub_path), "--assets-dir", str(self.art))
        self.assertEqual(ok.returncode, 0, ok.stderr)
        self.assertTrue(json.loads(ok.stdout)["ok"])
        # one downloaded file
        ok = self.run_py("verify_manifest.py", str(manifest), "--public-key", str(pub_path), "--file",
                         str(self.art / "tool-linux-x64"), "--os", "linux", "--arch", "x86_64")
        self.assertEqual(ok.returncode, 0, ok.stderr)
        # a spoiled manifest and a spoiled file are both refused with exit code 1
        manifest.write_bytes(manifest.read_bytes().replace(b"1.2.3", b"9.9.9", 1))
        bad = self.run_py("verify_manifest.py", str(manifest), "--public-key", str(pub_path))
        self.assertEqual(bad.returncode, 1)
        self.assertIn("FAIL", bad.stderr)

    def test_sign_with_env_and_no_key_leak(self):
        manifest = self.dir / "m.json"
        manifest.write_bytes(b'{"x":1}\n')
        text = pem(self.key).decode()
        body = text.splitlines()[1]
        for variant in (text, text.replace("\n", "\\n")):
            r = self.run_py("sign_manifest.py", str(manifest), env={"UPDATE_SIGNING_KEY": variant})
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertNotIn(body, r.stdout + r.stderr)
            self.assertNotIn("PRIVATE", r.stdout + r.stderr)
        sig = manifest.with_name("m.json.sig").read_bytes()
        keys = keys_of(self.key)
        self.assertEqual(vm.verify_signature(b'{"x":1}\n', sig, keys), "k0")

    def test_bad_key_does_not_echo_input(self):
        manifest = self.dir / "m.json"
        manifest.write_bytes(b"{}")
        secret = "-----BEGIN PRIVATE KEY-----\nTOPSECRETGARBAGE\n-----END PRIVATE KEY-----\n"
        r = self.run_py("sign_manifest.py", str(manifest), env={"UPDATE_SIGNING_KEY": secret})
        self.assertNotEqual(r.returncode, 0)
        self.assertNotIn("TOPSECRETGARBAGE", r.stdout + r.stderr)

    def test_missing_key(self):
        manifest = self.dir / "m.json"
        manifest.write_bytes(b"{}")
        r = self.run_py("sign_manifest.py", str(manifest))
        self.assertNotEqual(r.returncode, 0)

    def test_rsa_key_refused(self):
        from cryptography.hazmat.primitives.asymmetric import rsa

        rsa_key = rsa.generate_private_key(65537, 2048)
        data = rsa_key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption())
        manifest = self.dir / "m.json"
        manifest.write_bytes(b"{}")
        r = self.run_py("sign_manifest.py", str(manifest), env={"UPDATE_SIGNING_KEY": data.decode()})
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("Ed25519", r.stderr)


class RepositoryKeys(unittest.TestCase):
    """The key files committed to the repository."""

    def test_default_key_files_agree_and_are_valid(self):
        single = vm.load_keys(key_file=vm.DEFAULT_KEY_FILE)
        listed = vm.load_keys(keys_file=vm.DEFAULT_KEYS_FILE)
        self.assertEqual(len(single), 1)
        self.assertIn(single[0][1], [k for _, k in listed])
        for _, raw in listed:
            self.assertEqual(len(raw), 32)

    def test_default_loader_uses_the_list(self):
        self.assertEqual(vm.load_keys(), vm.load_keys(keys_file=vm.DEFAULT_KEYS_FILE))

    def test_malformed_key_list_rejected(self):
        with tempfile.TemporaryDirectory() as d:
            bad = Path(d) / "k.json"
            for text in ('{"keys": []}', '{"keys": [{"id": "a", "public_key": "AAAA"}]}', "not json", '{"nope": 1}'):
                bad.write_text(text)
                with self.subTest(text), self.assertRaises(vm.VerificationError):
                    vm.load_keys(keys_file=bad)


class SharedFixture(unittest.TestCase):
    """`release/testdata` is checked by the Rust client too (`installer::release`, test `the_shared_fixture...`).
    One manifest, one signature, one test key: the two implementations cannot drift apart on the schema.
    The test key is public on purpose; it signs nothing but this fixture."""

    DATA = RELEASE_DIR / "testdata"
    NOW = datetime(2026, 12, 14, tzinfo=timezone.utc)

    def check(self, **kw):
        keys = vm.load_keys(key_file=self.DATA / "test-public.key")
        return vm.check_manifest(
            (self.DATA / "latest.json").read_bytes(), (self.DATA / "latest.json.sig").read_bytes(), keys, now=self.NOW, **kw
        )

    def test_the_fixture_verifies_and_uses_the_assets_schema(self):
        r = self.check(installed_version="0.1.1")
        doc = r["manifest"]
        self.assertEqual(doc["version"], "9.9.9")
        self.assertIn("assets", doc)
        self.assertNotIn("files", doc)
        self.assertTrue(r["update_available"])
        self.assertTrue(r["forced"])  # below min_version 0.1.5
        self.assertEqual(vm.find_asset(doc, "windows", "x86_64")["name"], "example-windows-x64.exe")

    def test_the_release_key_does_not_verify_the_fixture(self):
        with self.assertRaises(vm.VerificationError):
            vm.check_manifest(
                (self.DATA / "latest.json").read_bytes(),
                (self.DATA / "latest.json.sig").read_bytes(),
                vm.load_keys(key_file=vm.DEFAULT_KEY_FILE),
                now=self.NOW,
            )

    def test_the_fixture_is_the_bytes_that_were_signed(self):
        raw = (self.DATA / "latest.json").read_bytes()
        self.assertNotIn(b"\r", raw)
        self.assertTrue(raw.endswith(b"\n"))


if __name__ == "__main__":
    unittest.main()
