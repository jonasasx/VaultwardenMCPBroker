#!/usr/bin/env python3
"""Decide whether a GitHub environment is protected well enough to hold the manifest signing key.

Reads the JSON answer of `GET /repos/{owner}/{repo}/environments/{name}` (from a file or the standard input) and
passes only when the environment shows both of these:

 * a protection rule `required_reviewers` with at least one reviewer: a person approves every run that reaches the
   secrets of the environment, so a changed or added workflow cannot sign unattended;
 * a deployment branch or tag policy (`deployment_branch_policy` is set: protected branches or custom
   policies): a branch that anyone can push cannot reach the secrets.

Anything else, including an environment that cannot be read, a name that is empty and an answer that is not JSON,
fails closed. Exit codes: 0 - protected, 1 - not shown to be protected, 2 - bad usage.

The refresh job of .github/workflows/release.yml runs this before it touches `UPDATE_SIGNING_KEY` (docs/releasing.md).
"""

from __future__ import annotations

import argparse
import json
import sys
from typing import Any


def problems(name: str, env: Any) -> list[str]:
    """Reasons why the environment is not shown to be protected; empty when it is."""
    out: list[str] = []
    if not name.strip():
        return ["the name of the environment is empty (set the repository variable REFRESH_ENVIRONMENT)"]
    if not isinstance(env, dict):
        return ["the answer of the API is not an environment"]
    if env.get("name") not in (None, name):
        out.append(f"the answer is about another environment ({env.get('name')!r})")
    rules = env.get("protection_rules")
    reviewers_ok = False
    if isinstance(rules, list):
        for r in rules:
            if isinstance(r, dict) and r.get("type") == "required_reviewers":
                rv = r.get("reviewers")
                if isinstance(rv, list) and len(rv) > 0:
                    reviewers_ok = True
    if not reviewers_ok:
        out.append("no rule `required reviewers` with at least one reviewer")
    policy = env.get("deployment_branch_policy")
    policy_ok = isinstance(policy, dict) and (
        policy.get("protected_branches") is True or policy.get("custom_branch_policies") is True
    )
    if not policy_ok:
        out.append("no deployment branch or tag policy (it must be `protected branches` or custom policies)")
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("name", help="the name of the environment (REFRESH_ENVIRONMENT)")
    ap.add_argument("--json", default="-", help="the answer of the API; `-` is the standard input")
    args = ap.parse_args(argv)
    try:
        raw = sys.stdin.read() if args.json == "-" else open(args.json, encoding="utf-8").read()
        env = json.loads(raw)
    except (OSError, ValueError) as e:
        print(f"refused: the environment {args.name!r} could not be read ({type(e).__name__})", file=sys.stderr)
        return 1
    found = problems(args.name, env)
    if found:
        print(f"refused: the environment {args.name!r} is not shown to be protected:", file=sys.stderr)
        for p in found:
            print(f"  - {p}", file=sys.stderr)
        return 1
    print(f"the environment {args.name!r} has required reviewers and a deployment branch or tag policy")
    return 0


if __name__ == "__main__":
    sys.exit(main())
