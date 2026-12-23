# Planned features

Internal revision rev.8 · Document edition 0.1.0 · Last edited 2026-12-23T22:05:38+00:00

None of this exists yet. The order follows how Remote Desktop Commander is actually used. Reading files, running and building with approved commands, editing files, and organizing them are built. Reading through Mesh is on trial. Changes and commands through Mesh come next.

| Order | Feature | Done when |
| --- | --- | --- |
| 1 | Changes and commands through Mesh, with approval in the Mobile Commander app. Reading is on trial, and Commander can already check signed approvals | Only signed-in clients connect. Each computer enforces its own policy, whatever Mesh asks. Turning off access ends open connections |
| 2 | Desktop app shows real grants and receipts, and can stop access | The owner can see and end any access without editing a file |
| 3 | Receipt log rotation, limits for undo copies and removed items, and a copy of the last hash kept elsewhere | A log that was cut short is detected |
| 4 | Second barrier: Landlock around Commander, and a system call filter for commands | A bug in Commander still cannot open files outside the grants, and a command cannot use risky kernel features |
