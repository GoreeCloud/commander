# Implemented features

Internal revision rev.9 · Document edition 0.1.0 · Last edited 2027-01-02T00:44:39+00:00

Commander is a development preview with no release. The device core is on trial on one computer, where it may read, edit, create and move files in two project folders. It may not remove files or run programs there. Linux is the only system tested.

## Device core (`service/`)

- Six read-only tools over MCP standard input and output: access summary, device status, file details, folder listing, text reading and search.
- Three tools to start, follow and stop programs that the owner approved. Each runs in a sandbox with no way to change your files, no network, memory and process limits, and a time limit.
- Owner policy that denies by default, with separate list, read and search permissions, a required end date within 90 days, and an emergency stop. It is read again for every call.
- Four tools to edit, create and list changes to text files, and to undo them. By default the owner approves each change. A version changed by another program is never overwritten.
- Builds in a private work area, with approved tool folders and memory and disk limits. Three tools list what was made, save one file with review and undo, and clear the area.
- Three tools to create folders, to move or rename, and to remove files and folders. Nothing is overwritten or erased, and each one can be undone. Removal has its own permission.
- Checking approvals that were signed on the owner's own device. Each one is good for one exact change. The app that signs is [Mobile Commander](https://github.com/GoreeCloud/mobile-commander).
- `call`, which uses one tool from a command line. Clients that only have Remote Desktop Commander can use Commander through it.
- Ending access also stops commands that are running.
- Folder boundary enforced by the Linux kernel. Links are never followed.
- Names that usually hold credentials are always hidden.
- A linked receipt for every call. If a receipt cannot be written, nothing is shared.

Limits are listed in [service/README.md](../service/README.md#known-limits).

## Programs that wait for the owner's phone

- [run/](../run/README.md) runs one exact command after the owner approved it on a phone. In use on one computer, with an end date.
- [merge/](../merge/README.md) merges one exact version of a pull request after the same kind of approval. Tested with a made-up GitHub. It has not merged a real one yet.

## Desktop app (repository root)

- Its own icon, in the window and in the application menu.
- Qt Quick inventory of device records that a person imports by hand, with search, filters and stale-data labels.
- A practice screen for AI consent and proposal review. It uses made-up data, grants nothing and changes nothing.

The desktop app and the device core are not connected to each other yet.
