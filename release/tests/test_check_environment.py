"""Tests of check_environment.py: when an environment may hold the signing key.

Run from the repository root:  python -m unittest discover -s release/tests -v
"""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

RELEASE_DIR = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RELEASE_DIR))

import check_environment as ce  # noqa: E402

PROTECTED = {
    "name": "release",
    "protection_rules": [
        {
            "type": "required_reviewers",
            "prevent_self_review": False,
            "reviewers": [{"type": "User", "reviewer": {"login": "someone"}}],
        },
        {"type": "branch_policy"},
    ],
    "deployment_branch_policy": {"protected_branches": False, "custom_branch_policies": True},
}


def run(name, env):
    """The exit code and the two output streams of the command for an answer of the API."""
    with tempfile.TemporaryDirectory() as d:
        f = Path(d) / "env.json"
        f.write_text(env if isinstance(env, str) else json.dumps(env), encoding="utf-8")
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = ce.main([name, "--json", str(f)])
        return code, out.getvalue(), err.getvalue()


class CheckEnvironment(unittest.TestCase):
    def test_reviewers_and_a_branch_policy_pass(self):
        code, out, _ = run("release", PROTECTED)
        self.assertEqual(code, 0)
        self.assertIn("required reviewers", out)

    def test_protected_branches_count_as_a_policy(self):
        env = json.loads(json.dumps(PROTECTED))
        env["deployment_branch_policy"] = {"protected_branches": True, "custom_branch_policies": False}
        self.assertEqual(run("release", env)[0], 0)

    def test_an_empty_name_fails_closed(self):
        # the repository variable is not set: no environment is named, so nothing is shown
        for name in ["", "   "]:
            code, _, err = run(name, PROTECTED)
            self.assertEqual(code, 1)
            self.assertIn("REFRESH_ENVIRONMENT", err)

    def test_no_reviewers_fails(self):
        env = json.loads(json.dumps(PROTECTED))
        env["protection_rules"] = [{"type": "branch_policy"}]
        code, _, err = run("release", env)
        self.assertEqual(code, 1)
        self.assertIn("required reviewers", err)

    def test_a_reviewers_rule_without_a_reviewer_fails(self):
        env = json.loads(json.dumps(PROTECTED))
        env["protection_rules"][0]["reviewers"] = []
        self.assertEqual(run("release", env)[0], 1)

    def test_a_wait_timer_alone_is_not_protection(self):
        env = json.loads(json.dumps(PROTECTED))
        env["protection_rules"] = [{"type": "wait_timer", "wait_timer": 30}]
        self.assertEqual(run("release", env)[0], 1)

    def test_no_branch_policy_fails(self):
        for policy in [None, {"protected_branches": False, "custom_branch_policies": False}, {}, "yes"]:
            env = json.loads(json.dumps(PROTECTED))
            env["deployment_branch_policy"] = policy
            code, _, err = run("release", env)
            self.assertEqual(code, 1, policy)
            self.assertIn("branch or tag policy", err)

    def test_an_environment_without_any_protection_fails_with_both_reasons(self):
        code, _, err = run("scratch", {"name": "scratch", "protection_rules": [], "deployment_branch_policy": None})
        self.assertEqual(code, 1)
        self.assertIn("required reviewers", err)
        self.assertIn("branch or tag policy", err)

    def test_an_answer_about_another_environment_fails(self):
        env = json.loads(json.dumps(PROTECTED))
        env["name"] = "other"
        code, _, err = run("release", env)
        self.assertEqual(code, 1)
        self.assertIn("another environment", err)

    def test_an_unreadable_answer_fails_closed(self):
        # the API refused or answered with something that is not an environment (`gh api` prints an error body)
        for raw in ["", "not json", json.dumps({"message": "Not Found", "status": "404"}), json.dumps([1, 2]), "null"]:
            code, _, err = run("release", raw)
            self.assertEqual(code, 1, raw)
            self.assertIn("refused", err)

    def test_a_missing_file_fails_closed(self):
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            self.assertEqual(ce.main(["release", "--json", "/no/such/file.json"]), 1)


if __name__ == "__main__":
    unittest.main()
