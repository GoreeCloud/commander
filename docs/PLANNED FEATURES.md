# Planned features

Internal revision rev.9 · Document edition 0.1.0 · Last edited 2027-01-02T00:44:39+00:00

None of this exists yet. The order follows how Remote Desktop Commander is actually used. Reading files, running and building with approved commands, editing files, and organizing them are built. Reading, changes and commands through Mesh are on trial on one computer.

| Order | Feature | Done when |
| --- | --- | --- |
| 1 | The same access through Mesh on a second computer, and for more folders. On the first one, reading, changes and commands are on trial, with approval in the Mobile Commander app | Only signed-in clients connect. Each computer enforces its own policy, whatever Mesh asks. Turning off access ends open connections |
| 2 | Desktop app shows real grants and receipts, and can stop access | The owner can see and end any access without editing a file |
| 2 | A setting for screenshots in the desktop app | The owner chooses between blocking, allowing until the app closes, and always allowing, where the system supports it |
| 3 | Receipt log rotation, limits for undo copies and removed items, and a copy of the last hash kept elsewhere | A log that was cut short is detected |
| 4 | Second barrier: Landlock around Commander, and a system call filter for commands | A bug in Commander still cannot open files outside the grants, and a command cannot use risky kernel features |
