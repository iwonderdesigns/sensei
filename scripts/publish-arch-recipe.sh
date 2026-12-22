#!/usr/bin/env bash
# Open a pull request that points the Arch recipe at a published release.
# Run from a clean checkout of main. Safe to rerun for the same tag.
set -euo pipefail
cd "$(dirname "$0")/.."
tag=${1:?Expected release tag}
[[ $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || exit 1
version=${tag#v}
recipe=packaging/arch/PKGBUILD
branch=arch-$tag

# Rerunning an older release must not move the recipe backwards.
current=$(sed -n 's/^pkgver=//p' "$recipe")
if [[ $(printf '%s\n' "$current" "$version" | sort -V | tail -n 1) != "$version" ]]; then
    echo "The recipe already targets the newer v$current"
    exit 0
fi
bash scripts/update-arch-package.sh "$tag"
if git diff --quiet -- "$recipe"; then
    echo "The recipe is already up to date"
    exit 0
fi

git switch -C "$branch"
git add "$recipe"
git -c user.name='github-actions[bot]' -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit -m "Update Arch package to $tag"
git push --force origin "HEAD:refs/heads/$branch"

open=$(gh pr list --head "$branch" --base main --state open --json url --jq '.[0].url // empty')
if [[ -n $open ]]; then
    echo "Updated $open"
    exit 0
fi
if ! gh pr create --base main --head "$branch" --title "Update Arch package to $tag" \
    --body "Points \`$recipe\` at the published $tag assets, using the SHA-256 values from its \`checksums.txt\`. \`scripts/test-arch-package.sh\` passed in the release workflow."; then
    echo "::error::Pushed $branch but could not open a pull request. Allow GitHub Actions to create pull requests in the repository's Actions settings, then rerun this job."
    exit 1
fi
