#!/bin/sh
# The only command the key for changes may run. It opens one of two doors and
# nothing else. Usage in authorized_keys: command="exec /PATH/doors.sh /PATH/FOLDER"
case "${SSH_ORIGINAL_COMMAND-}" in
    ask | decide) exec /usr/bin/python3 -I "$(dirname "$0")/door.py" wait "$1/$SSH_ORIGINAL_COMMAND.sock" ;;
esac
exit 1
