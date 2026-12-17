#!/usr/bin/env bash
# Homebrew installs one bundle and links the CLI it contains.
set -euo pipefail
tag=${1:?Expected release tag}
[[ $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || exit 1
version=${tag#v}
asset="Sensei_${version}_darwin_arm64.zip"
# Read back the published digest, so retries need no signing or rebuilding.
digest=$(gh release view "$tag" -R iwonderdesigns/sensei --json assets --jq ".assets[] | select(.name == \"$asset\") | .digest")
[[ $digest =~ ^sha256:[a-f0-9]{64}$ ]] || { echo "Missing published app digest" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cat > "$work/sensei.rb" <<RUBY
cask "sensei" do
  version "$version"
  sha256 "${digest#sha256:}"

  url "https://github.com/iwonderdesigns/sensei/releases/download/v#{version}/Sensei_#{version}_darwin_arm64.zip"
  name "Sensei"
  desc "Menu bar companion and CLI for recordings, notes, secrets and agent memory"
  homepage "https://github.com/iwonderdesigns/sensei"

  depends_on arch: :arm64
  depends_on macos: :sequoia

  app "Sensei.app"
  binary "#{appdir}/Sensei.app/Contents/MacOS/sensei"

  zap :not_required
end
RUBY
ruby -c "$work/sensei.rb"
umask 077
printf '%s\n' "${HOMEBREW_TAP_DEPLOY_KEY:?}" > "$work/key"
gh api meta --jq '.ssh_keys[] | "github.com " + .' > "$work/known_hosts"
export GIT_SSH_COMMAND="ssh -i '$work/key' -o IdentitiesOnly=yes -o BatchMode=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile='$work/known_hosts'"
git clone --depth=1 --branch main git@github.com:iwonderdesigns/homebrew-tap.git "$work/tap"
cd "$work/tap"
cp "$work/sensei.rb" Casks/sensei.rb
git add Casks/sensei.rb
if ! git diff --cached --quiet; then
  git -c user.name='github-actions[bot]' -c user.email='41898282+github-actions[bot]@users.noreply.github.com' commit -m "sensei $tag"
  git push origin main
fi
