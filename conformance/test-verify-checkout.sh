#!/usr/bin/env bash
# Source-free regression of checkout receipt identities using synthetic Git objects.
set -euo pipefail
verify=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/verify-checkout.sh
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
cd "$scratch"
git init -q
git config user.name 'Checkout fixture'
git config user.email 'fixture@example.invalid'
git symbolic-ref HEAD refs/heads/fixture
make_tree() {
  local blob
  blob=$(printf '%s' "$1" | git hash-object -w --stdin)
  printf '100644 blob %s\tfixture.txt\n' "$blob" | git mktree
}
root_tree=$(make_tree root)
base_tree=$(make_tree base)
head_tree=$(make_tree head)
integration_tree=$(make_tree integration)
root=$(git commit-tree "$root_tree" -m root)
base=$(git commit-tree "$base_tree" -p "$root" -m base)
head=$(git commit-tree "$head_tree" -p "$root" -m head)
third=$(git commit-tree "$root_tree" -p "$root" -m third)
equal=$(git commit-tree "$head_tree" -p "$base" -p "$head" -m equal)
integration=$(git commit-tree "$integration_tree" -p "$base" -p "$head" -m integration)
octopus=$(git commit-tree "$integration_tree" -p "$base" -p "$head" -p "$third" -m octopus)
count=0
at() { git update-ref refs/heads/fixture "$1"; }
accept() {
  local expected=$1 actual
  shift
  actual=$(bash "$verify" "$@")
  [[ "$actual" == "$expected" ]] || { printf 'wrong receipt: %s\n' "$actual" >&2; exit 1; }
  count=$((count+1))
}
reject() {
  local label=$1 output
  shift
  if output=$(bash "$verify" "$@" 2>&1); then
    printf 'accepted invalid %s: %s\n' "$label" "$output" >&2; exit 1
  fi
  [[ "$output" != *atto_ci_checkout* ]] || { echo "receipt on failure: $label" >&2; exit 1; }
  count=$((count+1))
}
at "$head"
accept "atto_ci_checkout event=push mode=push_tree tested_commit=$head tested_tree=$head_tree pr_head=$head head_tree=$head_tree base=" push "$head" "$head" ''
reject wrong-run push "$root" "$head" ''
reject wrong-push-head push "$head" "$root" ''
reject nonempty-push-base push "$head" "$head" "$base"
reject unsupported-event workflow_dispatch "$head" "$head" ''
reject missing-argument push "$head" "$head"
reject nonmerge pull_request "$head" "$head" "$root"
at "$equal"
accept "atto_ci_checkout event=pull_request mode=head_tree_equal tested_commit=$equal tested_tree=$head_tree pr_head=$head head_tree=$head_tree base=$base" pull_request "$equal" "$head" "$base"
at "$integration"
accept "atto_ci_checkout event=pull_request mode=integration_tree_only tested_commit=$integration tested_tree=$integration_tree pr_head=$head head_tree=$head_tree base=$base" pull_request "$integration" "$head" "$base"
reject swapped-parents pull_request "$integration" "$base" "$head"
reject wrong-base pull_request "$integration" "$head" "$root"
reject wrong-head pull_request "$integration" "$third" "$base"
at "$octopus"
reject extra-parent pull_request "$octopus" "$head" "$base"
printf 'checkout receipt regression: %d cases passed\n' "$count"
