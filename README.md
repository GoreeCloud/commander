# GoreeCloud Commander — native development foundation

Internal revision rev.6 · Document edition 0.1.0 · Last edited 2027-01-02T00:44:39+00:00

This repository has four separate parts. The desktop app is here at the root. The device core, which gives an AI client scoped access to chosen folders, is in [service/](service/README.md). A small program that merges pull requests after the owner approves each one on a phone is in [merge/](merge/README.md). Another one that runs one exact command after the same kind of approval is in [run/](run/README.md). The desktop app is not connected to the others yet. Project documents are in [docs/](docs/ROADMAP.md).

Everything here is a development preview for Linux. There is no release and nothing to install yet. GitHub builds and tests all four parts on every change.

Commander is licensed under [Apache-2.0](LICENSE). The desktop app uses Qt, which has its own license and is not included here. The device core's libraries are listed in [service/Cargo.lock](service/Cargo.lock) and keep their own licenses.

## Desktop app

Local-only Qt Quick inventory preview, no device control, networking, remote agent, persistent storage or integration claim. Qt 6.12.0 exact SDK, CMake, C++20. Build in a disposable directory with CMAKE_PREFIX_PATH pointing to the inspected Qt SDK. Run ctest --output-on-failure. Native smoke test uses offscreen software rendering; graphical/assistive technology qualification remains open. No third-party source or assets copied. Qt dependency/license redistribution qualification is pending; this is an engineering candidate, not a release. The browser prototype remains an independent regression reference.

AI Access Center: synthetic local consent rehearsal only, no MCP endpoint, network transport, credentials, real permission changes, or execution adapter.

The fictional display-density example demonstrates before/after review, local acknowledgment and reset/withdrawal behavior. It does not apply settings, create approval grants, or handle actual proposals.

Build modes: use CMake -DBUILD_TESTING=ON for the complete CTest suite and -DBUILD_TESTING=OFF for the normal application configuration without QtTest or compiled self-test paths. Test-only flags are rejected with exit code 64 by the normal binary. This is not a signed or distributable release.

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
