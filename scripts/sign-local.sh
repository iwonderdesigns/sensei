#!/bin/sh
set -eu

identity=${SENSEI_SIGN_IDENTITY:-}
if [ -z "$identity" ]; then
    identities=$(security find-identity -v -p codesigning)
    identity=$(printf '%s\n' "$identities" | awk '/"Developer ID Application: / {print $2}')
    case "$identity" in
        ''|*'
'*)
            echo "No unique Developer ID Application identity. Set SENSEI_SIGN_IDENTITY for stable signing." >&2
            exit 0
            ;;
    esac
fi

binary="${CARGO_TARGET_DIR:-target}/release/sensei"
codesign --force --sign "$identity" --identifier com.iwonderdesigns.sensei --timestamp=none "$binary"
codesign --verify --strict "$binary"
