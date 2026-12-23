# Commander device core

Internal revision rev.2 · Document edition 0.1.0 · Last edited 2026-12-23T12:21:57+00:00

A small program that lets an AI client read chosen folders, and run programs you approved, on one Linux computer. It is the part of Commander meant to replace Remote Desktop Commander. It is a development preview: not installed anywhere, not released, and not connected to real devices.

## What it does

| Tool | What it returns | Needs |
| --- | --- | --- |
| `commander_access` | The grants, what each allows and when it ends | a valid policy |
| `device_status` | System version, uptime, load, memory, free space | `allow_device_status` |
| `file_info` | Kind, size and last change | `list` |
| `list_directory` | One folder, sorted and in pages | `list` |
| `read_file` | Lines from a text file, with its SHA-256 | `read` |
| `search_files` | Matches in names, or in contents | `search`, plus `read` for contents |
| `start_command` | Starts an approved program and returns its first output | `run` and `read` |
| `read_output` | More output, and whether the program has ended | `run` and `read` |
| `stop_command` | Stops a program and everything it started | nothing more |

It cannot change your files or manage other processes, and it opens no network port. The client starts it and talks to it over standard input and output.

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
      "capabilities": ["list", "read", "search", "run"],
      "programs": ["/usr/bin/git", "/usr/bin/grep"],
      "expires_at": "2027-01-31T00:00:00Z"
    }
  ]
}
```

- Nothing is shared unless a grant names it. Every grant must end within 90 days.
- The policy must belong to the account running Commander, and no other account may be able to write to it.
- It is read again for every call. To stop all access at once, set `"disabled": true` or delete the file.
- `run` needs a list of programs, each a full path under `/usr`. There is no shell unless you list one. Leave out `run` and `programs` to allow reading only.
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
- Receipts hold the time, tool, grant, path and result. For a command they also hold its folder, program, arguments and how it ended. They never hold file contents, command output or search text.

## How commands are contained

Each command runs in its own [Bubblewrap](https://github.com/containers/bubblewrap) sandbox, with limits set by systemd.

| A command | Detail |
| --- | --- |
| Sees | The granted folder at `/work`, `/usr`, and an empty `/tmp` of 256 MB. The first two are read-only |
| Does not see | Your home folder, other folders, other programs, your settings and environment, files the client left open, or any network |
| Cannot find | Protected names, sockets and pipes in the granted folder. They are covered before it starts |
| Can use | 1 GB of memory, 128 processes, low processor priority and at most one hour. Four commands can run at once |
| Ends when | It finishes, its time is up, the client stops it, you end access, or Commander closes. Everything it started ends too |

If Bubblewrap is older than 0.12.0, or any part of the sandbox or its limits is missing, no command runs. Older versions have a [known flaw](https://github.com/containers/bubblewrap/security/advisories/GHSA-pxhw-h44j-8pfx).

## Known limits

- Protection by name cannot recognize a secret inside an ordinary file, or a hard link that gives a protected file an ordinary name.
- `verify-receipts` finds edits, removals and reordering. It cannot tell if lines were cut off the end, or if someone with this account rewrote the whole log. Keep a copy of the last hash somewhere else for that.
- Protected names are covered when a command starts. A protected file or socket created, renamed or moved into the folder while it runs is not covered.
- The program list says what a client may start, not everything that can happen inside. Programs such as `git`, `find` or a shell can start other programs from `/usr`. The sandbox is what contains them.
- The sandbox does not filter system calls. It can reach kernel features such as key storage, and a flaw in the Linux kernel could let a hostile program out, so do not run programs you believe are malicious.
- A command cannot use tools installed in your home folder, or keep any file it makes.
- The client name in a receipt is what the client calls itself. Nothing verifies it.
- Any program running as the same account can already read the same files. This limits the client, not the account.
- The receipt log grows without limit for now.
- Linux 5.6 or newer is required. Commands also need Bubblewrap 0.12.0, systemd with a user session, and user namespaces. Other systems are not supported.

## Protocol

MCP 2026-07-28 (stateless), and the older `initialize` handshake for 2025-11-25 and 2025-06-18. The message layer is about 350 lines written here. The official Rust SDK, `rmcp`, also supports the new version, but it brings an async runtime that this program does not need while it only answers one client over standard input. Move to `rmcp` before adding any network transport.

## Build and test

```console
$ cargo test --locked
$ cargo clippy --locked --all-targets -- -D warnings
$ cargo build --locked --release
```

The tests start the real program and the real sandbox, and use made-up files only. They fail where the sandbox cannot run.
