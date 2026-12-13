#!/usr/bin/env bash
# Package only. Both executables come from the same verified candidate.
set -euo pipefail
umask 077
tag=${1:?Expected release tag}
[[ $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || exit 1
version=${tag#v}
src=${SENSEI_PREBUILT_DIR:?Expected the directory of compiled binaries}
work=$(mktemp -d)
work=$(cd "$work" && pwd -P)
app="$work/Sensei.app"
bin="$app/Contents/MacOS"
zip="$PWD/target/Sensei_${version}_universal.zip"
keychain="$work/signing.keychain-db"
restore_search_list=false
cleanup() {
  if $restore_search_list; then
    security list-keychains -d user -s "${original[@]}"
  fi
  if [[ -f $keychain ]]; then security delete-keychain "$keychain"; fi
  rm -rf "$work"
}
trap cleanup EXIT
mkdir -p "$bin" "$app/Contents/Resources" target
cp desktop/icons/Sensei.icns "$app/Contents/Resources/"
cp desktop/Info.plist "$app/Contents/"
for field in CFBundleShortVersionString CFBundleVersion; do
  plutil -replace "$field" -string "$version" "$app/Contents/Info.plist"
done
for name in sensei sensei-desktop; do
  lipo -create "$src/aarch64-apple-darwin/release/$name" "$src/x86_64-apple-darwin/release/$name" -output "$bin/$name"
  archs=$(lipo -archs "$bin/$name")
  [[ $archs == *arm64* && $archs == *x86_64* ]]
  chmod 755 "$bin/$name"
done

# Local smoke tests use ad hoc signing and never produce a publishable ZIP.
if [[ ${2:-} == --local ]]; then
  zip="$PWD/target/Sensei-local.zip"
  sign=(--sign -)
else
  password=$(openssl rand -hex 32)
  printf '%s' "${MACOS_SIGN_P12:?}" | base64 -D > "$work/signing.p12"
  # codesign also needs the user search list for certificate chain lookup.
  security list-keychains -d user > "$work/search-list"
  original=()
  while IFS= read -r path; do
    [[ -z $path ]] || original+=("$path")
  done < <(sed -E 's/^[[:space:]]*"//; s/"[[:space:]]*$//' "$work/search-list")
  [[ ${#original[@]} -gt 0 ]] || { echo "Empty keychain search list" >&2; exit 1; }
  restore_search_list=true
  security create-keychain -p "$password" "$keychain"
  security list-keychains -d user -s "$keychain" "${original[@]}"
  security set-keychain-settings -lut 3600 "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security import "$work/signing.p12" -k "$keychain" -P "${MACOS_SIGN_PASSWORD:?}" -T /usr/bin/codesign
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
  identity=$(security find-identity -v -p codesigning "$keychain" | awk '/"Developer ID Application: / {print $2}')
  [[ $identity =~ ^[A-F0-9]{40}$ ]] || { echo "Expected one Developer ID identity" >&2; exit 1; }
  security find-identity -v -p codesigning | grep -F "$identity" >/dev/null || {
    echo "Imported Developer ID is missing from the user search list" >&2
    exit 1
  }
  sign=(--sign "$identity" --timestamp)
fi
for item in "$bin/sensei" "$app"; do
  codesign --force "${sign[@]}" --options runtime --entitlements macos/sensei.entitlements "$item"
done
codesign --verify --strict --deep "$app"
if [[ ${2:-} != --local ]]; then
  [[ $("$bin/sensei" --version) == "sensei $tag" ]]
  printf '%s' "${MACOS_NOTARY_KEY:?}" | base64 -D > "$work/AuthKey.p8"
  ditto -c -k --keepParent "$app" "$work/submission.zip"
  xcrun notarytool submit "$work/submission.zip" --key "$work/AuthKey.p8" \
    --key-id "${MACOS_NOTARY_KEY_ID:?}" --issuer "${MACOS_NOTARY_ISSUER_ID:?}" --wait --timeout 20m
  xcrun stapler staple "$app"
  xcrun stapler validate "$app"
  spctl --assess --type execute "$app"
fi
ditto -c -k --keepParent "$app" "$work/final.zip"
mv "$work/final.zip" "$zip"
echo "$zip"
