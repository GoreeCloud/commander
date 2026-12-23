# Implemented features

Internal revision rev.2 · Document edition 0.1.0 · Last edited 2026-12-23T12:21:57+00:00

Commander is a development preview. Nothing here is installed, released or connected to a real device. Linux is the only system tested.

## Device core (`service/`)

- Six read-only tools over MCP standard input and output: access summary, device status, file details, folder listing, text reading and search.
- Three tools to start, follow and stop programs that the owner approved. Each runs in a sandbox with read-only files, no network, memory and process limits, and a time limit.
- Owner policy that denies by default, with separate list, read and search permissions, a required end date within 90 days, and an emergency stop. It is read again for every call.
- Ending access also stops commands that are running.
- Folder boundary enforced by the Linux kernel. Links are never followed.
- Names that usually hold credentials are always hidden.
- A linked receipt for every call. If a receipt cannot be written, nothing is shared.

Limits are listed in [service/README.md](../service/README.md#known-limits).

## Desktop app (repository root)

- Qt Quick inventory of device records that a person imports by hand, with search, filters and stale-data labels.
- A practice screen for AI consent and proposal review. It uses made-up data, grants nothing and changes nothing.

The desktop app and the device core are not connected to each other yet.
