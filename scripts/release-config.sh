#!/usr/bin/env bash
# GoReleaser does not expand templates inside nFPM dependency lists.
set -euo pipefail
[[ $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
awk -v version="${1#v}" '
    /^      deb:/ { dependency = "sensei-cli (= " version ")" }
    /^      rpm:/ { dependency = "sensei-cli = " version }
    /dependencies: \["sensei-cli",/ {
        sub(/sensei-cli/, dependency)
        pinned++
    }
    { print }
    END { if (pinned != 2) exit 1 }
' .goreleaser.yml
