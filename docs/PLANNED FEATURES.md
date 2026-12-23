# Planned features

Internal revision rev.4 · Document edition 0.1.0 · Last edited 2026-12-23T17:27:58+00:00

None of this exists yet. The order follows how Remote Desktop Commander is actually used. Reading files, running and building with approved commands, and editing files are built. Folders, moves and removal come next.

| Order | Feature | Done when |
| --- | --- | --- |
| 1 | Create folders, and move or remove files | Each one can be undone, and removal needs its own permission |
| 2 | Private remote connection | Only signed-in clients connect, over the private network, using the official MCP SDK. Turning off access ends open connections |
| 3 | Desktop app shows real grants and receipts, and can stop access | The owner can see and end any access without editing a file |
| 4 | Receipt log rotation, limits for undo copies, and a copy of the last hash kept elsewhere | A log that was cut short is detected |
| 5 | Second barrier: Landlock around Commander, and a system call filter for commands | A bug in Commander still cannot open files outside the grants, and a command cannot use risky kernel features |
