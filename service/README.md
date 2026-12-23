# Commander device core

Internal revision rev.1 · Document edition 0.1.0 · Last edited 2026-12-23T10:31:01+00:00

A small program that lets an AI client read chosen folders on one Linux computer. It is the first part of Commander meant to replace Remote Desktop Commander. It is a development preview: not installed anywhere, not released, and not connected to real devices.

## What it does

| Tool | What it returns | Needs |
| --- | --- | --- |
| `commander_access` | The grants, what each allows and when it ends | a valid policy |
| `device_status` | System version, uptime, load, memory, free space | `allow_device_status` |
| `file_info` | Kind, size and last change | `list` |
| `list_directory` | One folder, sorted and in pages | `list` |
| `read_file` | Lines from a text file, with its SHA-256 | `read` |
| `search_files` | Matches in names, or in contents | `search`, plus `read` for contents |

It cannot write files, run commands or manage processes, and it opens no network port. The client starts it and talks to it over standard input and output.

## The policy

```json
{
  "schema": 1,
  "device_label": "Example computer",
  "allow_device_status": true,
  "deny_names": ["drafts"],
  "grants": [
    {
      "id": "projects",
      "root": "/srv/example/projects",
      "capabilities": ["list", "read", "search"],
      "expires_at": "2027-01-31T00:00:00Z"
    }
  ]
}
```

- Nothing is shared unless a grant names it. Every grant must end within 90 days.
- The policy must belong to the account running Commander, and no other account may be able to write to it.
- It is read again for every call. To stop all access at once, set `"disabled": true` or delete the file.
- An error anywhere in the policy means no access at all.

```console
$ gc-commander check-policy policy.json
$ gc-commander serve --policy policy.json --receipts receipts.jsonl
$ gc-commander verify-receipts receipts.jsonl
```

## How it stays inside the grant

- The Linux kernel enforces the folder boundary through `openat2`, so swapping a folder for a link during a read does not get out. Links are listed but never followed.
- Names that usually hold credentials, such as `.ssh`, `.env`, `*.key` and `*.kdbx`, are always hidden. The policy can add names but cannot remove these.
- Every call, allowed or refused, is written to the receipt log before the answer is sent. If the log cannot be written, nothing is shared.
- Receipts hold the time, tool, grant, path and result. They never hold file contents or search text.

## Known limits

- Protection by name cannot recognize a secret inside an ordinary file, or a hard link that gives a protected file an ordinary name.
- `verify-receipts` finds edits, removals and reordering. It cannot tell if lines were cut off the end, or if someone with this account rewrote the whole log. Keep a copy of the last hash somewhere else for that.
- The client name in a receipt is what the client calls itself. Nothing verifies it.
- Any program running as the same account can already read the same files. This limits the client, not the account.
- The receipt log grows without limit for now.
- Linux 5.6 or newer is required. Other systems are not supported.

## Protocol

MCP 2026-07-28 (stateless), and the older `initialize` handshake for 2025-11-25 and 2025-06-18. The message layer is about 300 lines written here. The official Rust SDK, `rmcp`, also supports the new version, but it brings an async runtime that this program does not need while it only answers one client over standard input. Move to `rmcp` before adding any network transport.

## Build and test

```console
$ cargo test --locked
$ cargo clippy --locked --all-targets -- -D warnings
$ cargo build --locked --release
```

The tests start the real program and use made-up files only.
