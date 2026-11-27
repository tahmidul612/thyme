#!/usr/bin/env bash
# Enforce Conventional Branch naming (https://conventional-branch.github.io).
# Allowed: main | <type>/<description>, where type is feature, feat, bugfix,
# fix, hotfix, release or chore, and description is lowercase kebab-case
# (release/ may also contain dots, e.g. release/v1.2.0).
set -euo pipefail

branch="$(git symbolic-ref --quiet --short HEAD 2>/dev/null || true)"

# Detached HEAD (rebase, bisect): nothing to check.
[[ -z "$branch" ]] && exit 0

[[ "$branch" == "main" ]] && exit 0

pattern='^((feature|feat|bugfix|fix|hotfix|chore)/[a-z0-9]+(-[a-z0-9]+)*|release/[a-z0-9]+([.-][a-z0-9]+)*)$'

if [[ "$branch" =~ $pattern ]]; then
    exit 0
fi

cat >&2 <<EOF
✗ Branch name '$branch' does not follow Conventional Branch naming.

  Use <type>/<short-description>, lowercase kebab-case:
    feature/lockscreen-drift   bugfix/token-refresh   hotfix/greeter-crash
    chore/update-deps          release/v0.2.0
  Types: feature (feat), bugfix (fix), hotfix, release, chore.

  Rename with: git branch -m <new-name>
EOF
exit 1
