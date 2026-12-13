#!/usr/bin/env bash
# Prints the release tag a workflow run is tied to, or nothing when it is not tied to a tag
# (a dry run of a branch or a commit). Fails on a tag that is not vX.Y.Z[-prerelease].
#
# Environment: EVENT_NAME (github.event_name), REF_TYPE (github.ref_type), REF_NAME (github.ref_name),
# INPUT_REF (the `ref` input of a manual run, may be empty).
set -euo pipefail

tag=""
if [ "${EVENT_NAME:-}" = push ]; then
  tag="${REF_NAME:-}"
elif [ -n "${INPUT_REF:-}" ]; then
  case "$INPUT_REF" in v[0-9]*) tag="$INPUT_REF" ;; esac
elif [ "${REF_TYPE:-}" = tag ]; then
  tag="${REF_NAME:-}"
fi

if [ -n "$tag" ] && ! [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "not a release tag (want vX.Y.Z or vX.Y.Z-suffix): $tag" >&2
  exit 1
fi
printf '%s' "$tag"
