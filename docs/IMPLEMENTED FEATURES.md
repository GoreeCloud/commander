# Implemented features

Internal revision rev.11 · Document edition 0.1.0 · Last edited 2027-01-02T08:11:00+00:00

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
- Shows every permission of Commander's programs: what it allows, where, who decides, how often it was used and when it ends.
- Ends one permission, stops one approved command, or stops everything. Undoing a stop asks for the account's password.
- Gives access to one folder, with an end date and the account's password. It refuses folders that hold settings, secrets or Commander's own lists.
- A setup guide at the first start, and four tips at the real buttons. Both can be shown again.
- Settings that can be searched: screenshots, look, notifications, keyboard, AI, privacy, GoreeCloud Labs, support and about.
- Messages on the desktop and through GoreeCloud Notify, without names. Counting on this computer only, with an off switch.
- Shows what runs, what ended and every receipt, with search and filters. It checks that no receipt was changed or removed, and saves a copy.
- Says when the link to Mesh has stopped, and starts it again.
- Covers folder names and commands in screenshots until the owner chooses to show them.
- Light and dark, small windows, keyboard use, and three movements of its own that stay still when the system asks for less movement.

Tested with a made-up computer on Linux. The password store was tested with a separate GNOME keyring. Not tested yet: daily use on a real desktop, a screen reader, the password prompt, and a real AI server.
