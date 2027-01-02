# Planned features

Internal revision rev.11 · Document edition 0.1.0 · Last edited 2027-01-02T08:11:00+00:00

None of this exists yet. The order follows how Remote Desktop Commander is actually used. Reading files, running and building with approved commands, editing files, and organizing them are built. Reading, changes and commands through Mesh are on trial on one computer.

| Order | Feature | Done when |
| --- | --- | --- |
| 1 | The same access through Mesh on a second computer, and for more folders. On the first one, reading, changes and commands are on trial, with approval in the Mobile Commander app | Only signed-in clients connect. Each computer enforces its own policy, whatever Mesh asks. Turning off access ends open connections |
| 2 | The desktop app in daily use: installed, with a screen reader, and connected to GoreeCloud UI, Mesh, Identity, Open Sync, Wardveil and GoreeShield | The owner uses it instead of editing files |
| 3 | Receipt log rotation, limits for undo copies and removed items, and a copy of the last hash kept elsewhere | A log that was cut short is detected |
| 4 | Second barrier: Landlock around Commander, and a system call filter for commands | A bug in Commander still cannot open files outside the grants, and a command cannot use risky kernel features |
