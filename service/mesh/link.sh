#!/bin/bash
# Offers Commander's tools to Mesh, over a connection that this computer makes
# outward. Mesh cannot reach in: the far end can only answer with one session,
# and when that session ends, so does this script.
# Usage: link.sh SSH_CONFIG HOST GC_COMMANDER POLICY RECEIPTS [CHANGES DOOR]
# Without CHANGES no tool can change a file, whatever the policy says.
# DOOR is ask, for an AI client whose changes may wait for the owner, or decide,
# for the owner's phone, which can only list, read and decide what waits.
set -euo pipefail
usage() { echo "usage: link.sh SSH_CONFIG HOST GC_COMMANDER POLICY RECEIPTS [CHANGES ask|decide]" >&2; exit 64; }
more=() door=()
case "$#:${7-}" in
    5:) ;;
    7:ask) more=(--changes "$6") door=(ask) ;;
    7:decide) more=(--changes "$6" --as approver) door=(decide) ;;
    *) usage ;;
esac
umask 077
folder=$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/gc-mesh-link.XXXXXX")
trap 'rm -rf "$folder"' EXIT
mkfifo "$folder/answers"
# A named pipe, not a file: Commander's answers go back into the connection.
# shellcheck disable=SC2094
/usr/bin/ssh -T -F "$1" "$2" "${door[@]}" < "$folder/answers" | "$3" serve --policy "$4" --receipts "$5" "${more[@]}" > "$folder/answers"
