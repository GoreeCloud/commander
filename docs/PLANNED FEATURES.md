# Planned features

Internal revision rev.1 · Document edition 0.1.0 · Last edited 2026-12-23T10:31:01+00:00

None of this exists yet. The order follows how Remote Desktop Commander is actually used: running commands comes first by a wide margin, then reading output, reading files and editing files.

| Order | Feature | Done when |
| --- | --- | --- |
| 1 | Run approved commands inside a sandbox, with output in pages, time limits and a stop button | A command cannot reach files, network or processes outside its grant, and stopping it ends everything it started |
| 2 | Edit and create files | Each change shows a before and after, checks that the file has not changed since it was read, and can be undone |
| 3 | Private remote connection | Only signed-in clients connect, over the private network, using the official MCP SDK. Turning off access ends open connections |
| 4 | Desktop app shows real grants and receipts, and can stop access | The owner can see and end any access without editing a file |
| 5 | Receipt log rotation, and a copy of the last hash kept elsewhere | A log that was cut short is detected |
| 6 | Second barrier around the program itself, such as Landlock | A bug in Commander still cannot open files outside the grants |
