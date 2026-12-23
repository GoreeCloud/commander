# Changes

Internal revision rev.7 · Document edition 0.1.0 · Last edited 2026-12-23T17:27:58+00:00

Nothing has been released.

## 2026-12-23

- Added the device core in `service/`: scoped, read-only file access and device status over MCP, with an owner policy and linked receipts.
- Added these six project documents.
- Made the source public under Apache-2.0, with GitHub checks for the device core.
- Began the first trial on a real folder, read-only. Listing, reading and searching matched the system's own answers for every file.
- Device core 0.4.0: approved commands can now build. They write in a private work area, may use tools from folders you name, and a finished file is saved with the same review and undo as any other change. Existing policies work as before and stay read-only.
- Device core 0.3.0: added file editing with owner review, a check against other programs' changes, and undo. Added `call`, so Commander can be used through Remote Desktop Commander. Existing policies work as before.
- Device core 0.2.0: added sandboxed commands with paged output, time limits and a stop tool. Policies without `run` work as before. Commands need Bubblewrap 0.12.0 and systemd.
- The founder approved Commander's [icon](https://github.com/GoreeCloud/brand-assets/tree/main/products/commander).

## 2026-12-17

- Started the Qt desktop app: device inventory, AI consent practice screen, proposal review practice screen, separate test builds, and a staged Linux install for checking only.
