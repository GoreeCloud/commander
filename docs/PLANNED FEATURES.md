# Planned features

Internal revision rev.3 · Document edition 0.1.0 · Last edited 2026-12-23T13:04:48+00:00

None of this exists yet. The order follows how Remote Desktop Commander is actually used. Reading files, running approved commands and editing files are built. Commands that can build come next.

| Order | Feature | Done when |
| --- | --- | --- |
| 1 | Commands that can build: a writable work area, approved tools outside `/usr`, and saving a chosen result | Only results the owner allowed reach the device, and each one can be undone |
| 2 | Create folders, and move or remove files | Each one can be undone, and removal needs its own permission |
| 3 | Private remote connection | Only signed-in clients connect, over the private network, using the official MCP SDK. Turning off access ends open connections |
| 4 | Desktop app shows real grants and receipts, and can stop access | The owner can see and end any access without editing a file |
| 5 | Receipt log rotation, and a copy of the last hash kept elsewhere | A log that was cut short is detected |
| 6 | Second barrier: Landlock around Commander, and a system call filter for commands | A bug in Commander still cannot open files outside the grants, and a command cannot use risky kernel features |
