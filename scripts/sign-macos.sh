#!/bin/sh
set -eu

case "${SIDESTEP_SIGN_MACOS:-0}" in
    0) exit 0 ;;
    1)
        printf '%s\n' 'Sidestep has no macOS distribution bundle yet. See docs/SIGNING.md.' >&2
        exit 1
        ;;
    *)
        printf '%s\n' 'Set SIDESTEP_SIGN_MACOS to 1 to request signing, or leave it unset.' >&2
        exit 1
        ;;
esac
