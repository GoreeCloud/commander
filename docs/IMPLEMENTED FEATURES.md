# Implemented features

Internal revision rev.8 · Document edition 0.1.0 · Last edited 2026-12-23T22:05:38+00:00

Commander is a development preview with no release. The device core is on trial on one computer, where it may read, edit, create and move files in two project folders. It may not remove files or run programs there. Linux is the only system tested.

## Device core (`service/`)

- Six read-only tools over MCP standard input and output: access summary, device status, file details, folder listing, text reading and search.
- Three tools to start, follow and stop programs that the owner approved. Each runs in a sandbox with no way to change your files, no network, memory and process limits, and a time limit.
- Owner policy that denies by default, with separate list, read and search permissions, a required end date within 90 days, and an emergency stop. It is read again for every call.
- Four tools to edit, create and list changes to text files, and to undo them. By default the owner approves each change. A version changed by another program is never overwritten.
- Builds in a private work area, with approved tool folders and memory and disk limits. Three tools list what was made, save one file with review and undo, and clear the area.
- Three tools to create folders, to move or rename, and to remove files and folders. Nothing is overwritten or erased, and each one can be undone. Removal has its own permission.
- Checking approvals that were signed on the owner's own device. Each one is good for one exact change. The app that signs is not built yet.
- `call`, which uses one tool from a command line. Clients that only have Remote Desktop Commander can use Commander through it.
- Ending access also stops commands that are running.
- Folder boundary enforced by the Linux kernel. Links are never followed.
- Names that usually hold credentials are always hidden.
- A linked receipt for every call. If a receipt cannot be written, nothing is shared.

Limits are listed in [service/README.md](../service/README.md#known-limits).

## Desktop app (repository root)

- Qt Quick inventory of device records that a person imports by hand, with search, filters and stale-data labels.
- A practice screen for AI consent and proposal review. It uses made-up data, grants nothing and changes nothing.

The desktop app and the device core are not connected to each other yet.
