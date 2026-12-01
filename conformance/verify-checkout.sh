#!/usr/bin/env bash
# Report the exact checked-out commit/tree; distinguish integration from head.
set -euo pipefail
if [[ $# != 4 ]]; then echo 'usage: verify-checkout EVENT RUN_SHA HEAD_SHA BASE_SHA' >&2; exit 2; fi
event=$1 expected=$2 head=$3 base=$4
actual=$(git rev-parse --verify HEAD)
[[ "$actual" == "$expected" ]] || { echo 'checkout SHA mismatch' >&2; exit 1; }
actual_tree=$(git rev-parse --verify 'HEAD^{tree}')
case "$event" in
  pull_request)
    [[ $(git rev-parse --verify 'HEAD^1') == "$base" && $(git rev-parse --verify 'HEAD^2') == "$head" ]] || { echo 'PR merge parents mismatch' >&2; exit 1; }
    head_tree=$(git rev-parse --verify "$head^{tree}")
    if [[ "$actual_tree" == "$head_tree" ]]; then mode=head_tree_equal; else mode=integration_tree_only; fi
    ;;
  push)
    [[ "$actual" == "$head" && -z "$base" ]] || { echo 'push identity mismatch' >&2; exit 1; }
    head_tree=$actual_tree; mode=push_tree
    ;;
  *) echo 'unsupported workflow event' >&2; exit 1 ;;
esac
printf 'atto_ci_checkout event=%s mode=%s tested_commit=%s tested_tree=%s pr_head=%s head_tree=%s base=%s\n' "$event" "$mode" "$actual" "$actual_tree" "$head" "$head_tree" "$base"
