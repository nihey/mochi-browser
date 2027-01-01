#!/bin/sh
# Compare committed Mochi code against Donut without touching the worktree.
set -eu

source_repo=https://github.com/donutbrowser/donutbrowser.git
if url=$(git remote get-url upstream 2>/dev/null); then
  case "$url" in
    https://github.com/donutbrowser/donutbrowser|https://github.com/donutbrowser/donutbrowser.git|git@github.com:donutbrowser/donutbrowser.git)
      source_repo=upstream ;;
    *)
      echo 'The upstream remote does not point to donutbrowser/donutbrowser.' >&2
      exit 2 ;;
  esac
fi

git fetch --no-tags "$source_repo" main
tip=$(git rev-parse --verify 'FETCH_HEAD^{commit}')
count=$(git rev-list --count "HEAD..$tip")
if [ "$count" = 0 ]; then
  printf 'This checkout already includes Donut main at %.12s.\n' "$tip"
  exit 0
fi

printf 'New commits on Donut main (%s)\n' "$count"
git --no-pager log --oneline "HEAD..$tip"
if preview=$(git merge-tree --write-tree --name-only HEAD "$tip"); then
  echo 'Git can merge these commits cleanly into the current HEAD.'
else
  status=$?
  [ "$status" = 1 ] || exit "$status"
  echo 'Git found conflicts. Review the following before merging.'
  printf '%s\n' "$preview" | sed '1d'
  exit 1
fi

printf 'To stage the reviewed update on a clean branch, run\n  git merge --no-ff --no-commit %s\n' "$tip"
