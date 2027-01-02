# GoreeCloud Commander — native development foundation

Internal revision rev.9 · Document edition 0.1.0 · Last edited 2027-01-02T08:51:13+00:00

This repository has four separate parts. The desktop app is here at the root. The device core, which gives an AI client scoped access to chosen folders, is in [service/](service/README.md). A small program that merges pull requests after the owner approves each one on a phone is in [merge/](merge/README.md). Another one that runs one exact command after the same kind of approval is in [run/](run/README.md). The desktop app reads the files of the others, and can give and end access. Project documents are in [docs/](docs/ROADMAP.md).

Everything here is a development preview for Linux. There is no release and nothing to install yet. GitHub builds and tests all four parts on every change.

Commander is licensed under [Apache-2.0](LICENSE). The desktop app uses Qt, which has its own license and is not included here. The device core's libraries are listed in [service/Cargo.lock](service/Cargo.lock) and keep their own licenses.

## Desktop app

A Qt Quick app for the owner of the computer. At the first start, a setup guide explains what it does and looks at what is ready. Then it shows who may use the computer through Commander, what runs right now, and every receipt. It reads the same files as the other parts, in `~/.config/gc-commander` and `~/.local/state/gc-commander`.

Taking access away works at once: end one permission, stop one approved command, or stop everything. Giving a permission, and undoing a stop, asks for the account's password first, through the system's own prompt.

- **Giving access:** one folder at a time, for 1, 7, 30 or 90 days: read files, change files, use programs in the sandbox, or run any command that the owner approves on a phone. The home folder as a whole, hidden folders, system folders, folders of other accounts, folders named like a secret and Commander's own folders are refused. After the password, everything is looked at once more, and Commander's own program reads the new list before it is saved. Through Mesh, reading works right away. For everything else, Mesh has a list of its own that must name the new permission too; the app says so, and can't change that list.
- **Lists:** it changes one only if nobody else changed it in the meantime, and only that one permission. The version before is kept beside it, with `.before-app` at the end of its name.
- **Receipts:** it checks that no line was changed or removed, and says so if one was. While it is open, it also notices a log that was cut short.
- **Screenshots:** folder names and commands are covered until the owner chooses to show them, because an app on Linux can't reliably block screenshots.
- **Messages:** while it is open, it can say on the desktop that something started, was refused or ends soon, without any names. It can send the same messages through GoreeCloud Notify if the owner connects it.
- **Counting:** how often the owner uses the app, as numbers in its settings file. Nothing is sent. One switch turns it off, and one button clears it.
- **AI:** the app has no AI feature yet. A server or a key can be tested and saved. The secret stays in the computer's password store and goes only to its own address.
- **Network:** the app itself connects to something only when the owner tests an AI server or key.
- **Not there yet:** frosted glass, which GoreeCloud UI does not offer for Qt, and the connection to GoreeCloud UI, Mesh, Identity, Open Sync, Wardveil and GoreeShield.

**Build:** Qt 6.12.0 exactly, with Qt SVG, CMake and C++20, in a folder of its own, with `CMAKE_PREFIX_PATH` pointing to Qt. `-DBUILD_TESTING=ON` adds the tests, which use a made-up computer and save a picture of every page in `screens`. `-DBUILD_TESTING=OFF` builds the app without them; it refuses the test switches with exit code 64. The app uses the fonts Roboto and Roboto Mono if they are installed. Qt is not included here, and whether it can be passed on with the app is not settled. This is a development preview, not a release.

## Icon and menu entry

The icon is the official “One screen, another machine” from [brand-assets](https://github.com/GoreeCloud/brand-assets/tree/main/products/commander), approved by the founder on December 23, 2026. It is kept here byte for byte in [desktop/](desktop/), and a check fails if it changes. The artwork is not covered by the software license. In the application menu the app is called **Commander**.

## Development installation staging

For a normal build, use `cmake --install <normal-build> --prefix <new-private-staging-directory>`.
The staged tree contains the application, its entry for the application menu, its icon
and this README. It has no bundled Qt SDK, signed package or release. The exact qualified Qt 6.12.0
developer runtime must be available separately. Do not install to system paths
or redistribute this stage until runtime dependencies, licensing, signing,
install/upgrade/recovery, and platform acceptance are qualified.
Testing builds deliberately have no installation rules.
