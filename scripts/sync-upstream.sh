#!/usr/bin/env bash
# Keep your fork's master and feature branch in sync with upstream.
#
# Usage:
#   scripts/sync-upstream.sh [branch]
#
# If [branch] is omitted, uses the current branch.

set -euo pipefail

UPSTREAM="https://github.com/1jehuang/jcode.git"
BRANCH="${1:-$(git branch --show-current)}"

echo "Fetching upstream..."
if git remote | grep -qx upstream; then
    git fetch upstream
else
    git remote add upstream "$UPSTREAM"
    git fetch upstream
fi

echo "Updating local master from upstream/master..."
git checkout master
git pull upstream master --ff-only

echo "Pushing master to your origin..."
git push origin master

echo "Rebasing ${BRANCH} onto upstream/master..."
git checkout "$BRANCH"
git rebase upstream/master

echo "Force-pushing ${BRANCH} to your fork..."
git push --force-with-lease origin "$BRANCH"

echo "Done. ${BRANCH} is now based on the latest upstream/master."
