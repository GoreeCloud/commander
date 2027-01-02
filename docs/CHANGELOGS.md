# Changes

Internal revision rev.20 · Document edition 0.1.0 · Last edited 2027-01-02T08:51:13+00:00

Nothing has been released.

## 2027-01-02

- The desktop app has a setup guide in four steps at the first start, and tips that point at the real buttons. Both can be ended at any time and shown again.
- Access can be given in the app: read files, change files, use programs in the sandbox, or run any command that is approved on a phone. Each one is for one folder, ends by itself within 90 days, and needs the account's password.
- New settings: look, notifications, keyboard with shortcuts that can be changed, AI, privacy, GoreeCloud Labs, support with a report that is saved as a file, and about. They can be searched.
- The desktop app now also uses Qt's D-Bus and Network modules. Its version is 0.3.0.
- Corrected in 0.3.1: the app said that an assistant may change files, use programs or run commands as soon as the owner allows it. Through Mesh that is only true for reading. Before confirming and afterwards, the app now says that Mesh has to let it through as well, and shows the name that Mesh needs.
- The desktop app has real screens. It shows who may use the computer, what runs and every receipt. It can end one permission, stop one approved command, or stop everything, and it covers private details in screenshots unless the owner says otherwise. Starting access again needs the account's password.
- The two practice screens are gone: the device list that was filled by hand, and the rehearsal of AI consent. They are still in the history, up to commit `3c52f04`.
- The desktop app has its approved icon, in its window and in the application menu, where it is called Commander. Qt's SVG module is now needed to build it.
- GitHub builds the desktop app and runs its tests on every change. Before, this was only done by hand.
- Corrected these project documents: approval on a phone is built and in use for file changes and commands.

## 2026-12-25

- Added [run/](../run/README.md), a separate program that runs one exact command only after the owner approved it on a phone. It is tested with real commands in made-up folders, and not installed anywhere. The phone pages for it are not built yet.
- Stopping a command in the sandbox can be tied to the grant it was started in.
- Added [merge/](../merge/README.md), a separate program that merges a pull request on GitHub only after the owner approved exactly that version on a phone. It is tested against a made-up GitHub, and not installed anywhere. The phone screens for it are not built yet.
- The device core's protocol, policy reading and signature check can now be used by that program. What the device core does has not changed.

## 2026-12-24

- The link to Mesh can also carry changes that wait for the owner's phone, over a second key with one door for asking and one for deciding. The reading link is unchanged. The device core did not change.

## 2026-12-23

- Added the device core in `service/`: scoped, read-only file access and device status over MCP, with an owner policy and linked receipts.
- Added these six project documents.
- Made the source public under Apache-2.0, with GitHub checks for the device core.
- Began the first trial on a real folder, read-only. Listing, reading and searching matched the system's own answers for every file.
- Began the first trial of reading through GoreeCloud Mesh, between two computers and for one folder.
- Added two small scripts and a test for reading through GoreeCloud Mesh. The computer with the files connects outward, so nothing has to reach in. This replaces the first design, which needed the opposite direction.
- Widened the trial: Commander may now edit, create and move files in two real project folders, with undo. Its first real job was updating these documents.
- Device core 0.6.0: a change that waits for the owner can be approved with a signature from the owner's own device, such as a phone. The phone app is not built yet. Versions before 0.6.0 cannot read the change records that 0.6.0 makes.
- Device core 0.5.0: added creating folders, moving and renaming, and removal with undo. Removal has its own permission, `remove`. A grant with `write` can now also create folders and move items. Versions before 0.5.0 cannot read the undo records that 0.5.0 makes.
- Device core 0.4.0: approved commands can now build. They write in a private work area, may use tools from folders you name, and a finished file is saved with the same review and undo as any other change. Existing policies work as before and stay read-only.
- Device core 0.3.0: added file editing with owner review, a check against other programs' changes, and undo. Added `call`, so Commander can be used through Remote Desktop Commander. Existing policies work as before.
- Device core 0.2.0: added sandboxed commands with paged output, time limits and a stop tool. Policies without `run` work as before. Commands need Bubblewrap 0.12.0 and systemd.
- The founder approved Commander's [icon](https://github.com/GoreeCloud/brand-assets/tree/main/products/commander).

## 2026-12-17

- Started the Qt desktop app: device inventory, AI consent practice screen, proposal review practice screen, separate test builds, and a staged Linux install for checking only.
