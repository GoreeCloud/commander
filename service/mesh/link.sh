#!/bin/bash
# Offers Commander's reading tools to Mesh, over a connection that this computer
# makes outward. Mesh cannot reach in: the far end can only answer with one
# Gateway session, and when that session ends, so does this script.
# Usage: link.sh SSH_CONFIG HOST GC_COMMANDER POLICY RECEIPTS
set -euo pipefail
[ $# -eq 5 ] || { echo "usage: link.sh SSH_CONFIG HOST GC_COMMANDER POLICY RECEIPTS" >&2; exit 64; }
umask 077
folder=$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/gc-mesh-link.XXXXXX")
trap 'rm -rf "$folder"' EXIT
mkfifo "$folder/answers"
# A named pipe, not a file: Commander's answers go back into the connection.
# shellcheck disable=SC2094
/usr/bin/ssh -T -F "$1" "$2" < "$folder/answers" | "$3" serve --policy "$4" --receipts "$5" > "$folder/answers"
