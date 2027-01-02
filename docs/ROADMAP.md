# Roadmap

Internal revision rev.12 · Document edition 0.1.0 · Last edited 2027-01-02T00:44:39+00:00

| Step | Outcome | State |
| --- | --- | --- |
| 0. Foundation | Source ownership, license, icon, dependency review | In progress. Source is public under Apache-2.0. The [icon](https://github.com/GoreeCloud/brand-assets/tree/main/products/commander) is approved, and the desktop app uses it |
| 1. Read | Scoped, read-only access to files and device status | Built and tested. On trial with two real folders |
| 2. Run and edit | Sandboxed commands, then reviewed file changes | Commands, builds, editing and organizing files are built and tested. Editing, creating and moving are on trial with two real folders, commands with one. Saving builds and removal are not used on real files yet |
| 3. Connect | Private remote access for signed-in clients, through Mesh | Reading, changes and commands are on trial between two computers. Changes, and commands outside the sandbox, wait for the owner's phone |
| 4. Side by side | Commander runs next to Remote Desktop Commander on one computer, and results are compared | Tried once with a made-up file: both edited it and nothing was lost. Real use is not started |
| 5. Replace | Remote Desktop Commander is turned off, one computer at a time, with a way back | Not started |

Remote Desktop Commander stays in charge until step 5 is accepted for each computer. Stable and Anchor also need all six platform systems, a vulnerability check of the exact release, signing, and recovery tests.
