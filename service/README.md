# Commander device core

Internal revision rev.10 · Document edition 0.1.0 · Last edited 2026-12-23T22:05:38+00:00

A small program that lets an AI client read chosen folders, change and organize files there, and run or build with programs you approved, on one Linux computer. It is the part of Commander meant to replace Remote Desktop Commander. It is a development preview with no release. The founder is trying it on one computer, where it may read, edit, create and move files in two project folders. It may not remove files or run programs there.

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
| `edit_file` | Replaces exact pieces of text and shows the difference | `write` and `read` |
| `write_file` | Creates a text file, or replaces a whole one | `write` and `read` |
| `create_folder` | Creates one folder | `write` and `read` |
| `move_item` | Moves or renames one file or folder inside a grant | `write` and `read` |
| `remove_item` | Removes one file, or one folder with everything in it | `remove`, `write` and `read` |
| `undo_change` | Puts back the version from before a change, a moved item or a removed one | `write` and `read` |
| `list_changes` | Recent changes and what became of them | `write` and `read` |
| `list_results` | What commands made, changed or deleted in the work area | `run`, `read` and a work area |
| `save_result` | Copies one finished file from the work area to the real folder | `run`, `read`, `write` and a work area |
| `clear_work_area` | Empties the work area | `run` and a work area |

It cannot manage other processes, and it opens no network port. The client starts it and talks to it over standard input and output.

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
- `run` needs a list of programs, each a full path under `/usr` or a tool folder (see [Builds](#builds)). There is no shell unless you list one. Leave out `run` and `programs` to allow reading only.
- `write` lets a client ask to edit and create files, create folders, and move or rename. You approve each change, unless the grant also has `"changes": "apply"`.
- `remove` lets a client ask to remove files and folders. It is separate, and needs `write` too.
- An error anywhere in the policy means no access at all.

```console
$ gc-commander check-policy policy.json
$ gc-commander serve --policy policy.json --receipts receipts.jsonl --changes undo
$ gc-commander verify-receipts receipts.jsonl
```

## How it stays inside the grant

- The Linux kernel enforces the folder boundary through `openat2`, so swapping a folder for a link during a read does not get out. Links are listed but never followed.
- Names that usually hold credentials, such as `.ssh`, `.env`, `*.key` and `*.kdbx`, are always hidden. The policy can add names but cannot remove these.
- Every call, allowed or refused, is written to the receipt log before the answer is sent. If the log cannot be written, nothing is shared.
- Receipts hold the time, tool, grant, path and result. For a command they also hold its folder, program, arguments and how it ended. They never hold file contents, command output or search text.

## How file changes work

1. The client reads a file and gets its SHA-256.
2. It sends the change with that SHA-256. If anyone changed the file since, the change is refused.
3. Without `"changes": "apply"`, the change waits for you:

```console
$ gc-commander changes --policy policy.json --receipts receipts.jsonl --changes undo
$ gc-commander show    --policy policy.json --receipts receipts.jsonl --changes undo e1
$ gc-commander apply   --policy policy.json --receipts receipts.jsonl --changes undo e1
```

Use `discard` to turn a change down and `undo` to take one back. `show` always shows the whole change, and marks invisible characters.

- The new version is swapped in as one step, then the old one is checked again. If another program got in between, its version goes back in place.
- The `--changes` folder keeps a copy of each file before and after. Commander creates it, private to your account. The copies hold file contents, so protect that folder like the files themselves.
- These cannot be changed: links, files with more than one name, special permissions or another owner, protected names, and names that make other programs run something, such as `.git`, `.bashrc` and `.config`.
- A folder that holds the policy, the receipts, the undo copies or Commander itself cannot be changed at all.

## Folders, moves and removal

These follow the same rules as file changes: you approve each one unless the grant says `"changes": "apply"`, and each one can be undone.

- **Nothing is overwritten.** A move only lands on a free name. An undo is refused if something newer has taken the old name.
- **Nothing is erased.** A removed item moves into the `--changes` folder and stays there, so the space is not freed. Undo brings back the same item. To free the space, delete that change's folder yourself.
- **You see what goes.** To remove something, a client first asks for a preview. It lists everything in a folder and gives a SHA-256 to send back. If anything in the folder is added, removed or changed after that, the removal is refused.
- **Some folders stay.** A folder is not moved or removed if it holds protected names, startup files such as `.git`, sockets, another disk, anything from another account, or more than 20,000 items.
- **Moves stay inside one grant.** Links are never moved by themselves, only inside a folder that is moved.
- **Undoing a new folder** only works while it is empty.

If the `--changes` folder is on another disk, single files up to 64 MB can still be removed, using a copy. Undo then restores the contents and permissions, but not the old date. Whole folders cannot be removed that way.

## Builds

Commands are read-only unless the grant has a `build` section. Then each one can write, but only in a private work area:

```json
"build": {
  "tools": ["/opt/example/compiler"],
  "environment": {"BUILD_MODE": "offline"},
  "memory_mb": 2048,
  "disk_mb": 4096
}
```

- The command sees your folder at `/work` and can create, change and delete files there. Everything it does lands in the work area. Your real folder never changes.
- The work area is kept for the next command, so repeated builds are fast. `clear_work_area` starts over.
- `save_result` copies one finished file to the real folder. It follows the same rules as any other file change: you approve it unless the grant says otherwise, and it can be undone. It can save files up to 64 MB, including programs.
- `tools` lists folders with compilers or libraries. Commands see them read-only, their `bin` folders are searched first, and protected names in them stay hidden. A tool folder that any account can change is refused.
- Every setting is optional. `"build": {}` gives a work area with 2 GB of memory and 4 GB of disk space.
- One command at a time can use a work area. It is stopped if the work area grows past its limit, or if the disk has less than 2 GB free. This is checked every five seconds, so a fast program can go somewhat over.
- There is no network, so anything a build downloads must already be there.
- Work areas are kept in the `--changes` folder. That folder must be on a disk that supports Linux overlays, such as ext4 or Btrfs.

## Approving from your phone

A change that waits for you can be approved on another device that holds its own key. This is the part on the computer with the files. The phone app for it is in development: [Mobile Commander](https://github.com/GoreeCloud/mobile-commander).

You put the public key of the device in the policy. Nobody can add a key from outside:

```json
"approvers": [{"name": "phone", "key": "<PUBLIC KEY IN HEXADECIMAL>"}]
```

The device talks to `gc-commander serve --as approver`. That role has three tools and no others, and AI clients never see them:

| Tool | What it does |
| --- | --- |
| `list_proposals` | Lists the changes that wait, in grants that are still open |
| `read_proposal` | Returns the statement to sign, or the contents from before and after |
| `decide_proposal` | Accepts a signed decision to apply the change or turn it down |

**What the device signs** is a text with one fact on each line: the change, a random number, who asked and when, the grant, the action, the paths, and the SHA-256 of the contents before and after. Two lines follow, `decision:` and `until:`. Commander writes the same text from its own record and checks the signature against it.

- An approval is good for exactly one change and one decision, and for five minutes at most. It cannot be used again, even after an undo.
- Whoever carries the messages can hold them back, but cannot change what was approved. The device must check the contents against the SHA-256 in the statement before it shows them.
- Every other rule still applies. A file that changed meanwhile, an ended grant or the emergency stop refuse an approval with a good signature.
- The key is an ECDSA P-256 key, as Android exports it, and the signature uses SHA-256. [ring](https://github.com/briansmith/ring) checks it. Commander holds no private key.
- Changes that were proposed before version 0.6.0 can only be decided on the computer itself.

**Turning down without a fingerprint.** Since 0.7.0 the device can hold a second key that needs no fingerprint and can only turn changes down. The approver key vouches for it once, by signing two lines: `GoreeCloud Commander deny key 1` and `key: <PUBLIC KEY IN HEXADECIMAL>`. The device then sends `deny_key` and `vouched` with each such decision. Nothing about it is in the policy, and an approval signed with it is refused.

If you lose the device, take its key out of the policy. That works at once, also for its second key.

## Beside Remote Desktop Commander

Both can run on the same computer and work on the same files. Commander notices when the other one changed a file and refuses to overwrite it. Remote Desktop Commander has no such check: if it saves a file it read before Commander's change, Commander's change is lost. Do not let both edit one file at the same moment. The `before` and `after` copies remain in the changes folder.

A client that only has Remote Desktop Commander can use Commander through it, one tool at a time:

```console
$ gc-commander call --policy policy.json --receipts receipts.jsonl --changes undo commander_access
$ gc-commander call --policy policy.json --receipts receipts.jsonl read_file '{"grant": "projects", "path": "README.md"}'
$ gc-commander call --policy policy.json --receipts receipts.jsonl start_command '{"grant": "projects", "program": "git", "arguments": ["log", "-3"]}'
```

- The answer is one line of JSON. The exit code is 0 for an answer, 1 for a refusal and 64 for a mistake in the command.
- Use `-` in place of the JSON to send it on standard input. That avoids trouble with quotation marks.
- `start_command` waits for the program to end. Stopping `call` stops the program too, but leaves no receipt for how it ended.
- This does not limit Remote Desktop Commander itself. A client with its shell can still reach everything your account can, including the policy and the `apply` command.

## Reading through Mesh

[GoreeCloud Mesh](https://github.com/GoreeCloud/mesh) can let an AI client on another device use Commander's reading tools. Commander needs no network code or open port for this. The computer with the files connects out to the one with the Gateway, so nothing has to reach in.

1. **Give Mesh its own policy**, such as `mesh-policy.json`, with only `list`, `read` and `search`. Do not reuse a policy that allows changes.
2. **On the computer with the files**, make a new SSH key and an SSH settings file. Pin the host key of the other computer, turn off passwords and forwarding, and set `ServerAliveInterval`. Run [mesh/link.sh](mesh/link.sh) as a user service that restarts after it ends.
3. **On the computer with the Gateway**, install [mesh/door.py](mesh/door.py) and let the key do one thing. In `authorized_keys`, on one line:

```text
from="<ADDRESS>",restrict,command="exec /usr/bin/python3 -I <PATH>/door.py wait <SOCKET>" ssh-ed25519 <KEY>
```

4. **Add a service to the Gateway** with the command `/usr/bin/python3 -I <PATH>/door.py enter <SOCKET>`. Keep the socket in a folder that only this account can open.
5. **Review the tools** with `mesh-gateway -review`, and permit only `commander_access`, `file_info`, `list_directory`, `read_file` and `search_files`.

`link.sh` starts Commander without a folder for changes, so no tool can change a file, whatever the policy says. Someone who takes over the Gateway can read what the Mesh policy allows, and nothing more. Someone who takes the key can only wait behind the door. They could then answer Mesh with false contents, so protect the key like a password.

**Changes that wait for your phone** use a second key and two more doors, so the reading link stays as it is. Give them their own policy, with `write` in a grant that reviews changes and the phone under `approvers`.

- On the computer with the files, run `link.sh SSH_CONFIG HOST GC_COMMANDER POLICY RECEIPTS CHANGES ask` and the same with `decide`, as two user services with the same policy and folder for changes.
- On the other computer, install [mesh/doors.sh](mesh/doors.sh) beside `door.py`. The key may run only `command="exec <PATH>/doors.sh <FOLDER>"`.
- The Gateway enters `<FOLDER>/ask.sock`. The phone's hub enters `<FOLDER>/decide.sock`.

Someone who takes over that computer can then ask for changes and hold messages back. They cannot approve anything, because the key for that is in the phone.

**Commands** need no phone, because the [sandbox](#how-commands-are-contained) keeps them from changing the folder or using a network. Someone who takes over the Gateway can run the listed programs there and read what they can read, and nothing more.

- Add a grant with `run` and the programs to the policy of the `ask` service. A `build` section lets tests and builds write in the work area. Leave out `write`, so that nothing can be saved from it.
- In the Gateway, permit `read_output`, and put `start_command`, `stop_command` and `clear_work_area` under `changes`. Its grant names the Commander grants in `where`, so a client has to send `grant` with `stop_command` too.
- Commands end when the link ends.
- Git works only in a complete clone. In a linked worktree the history lies outside the granted folder.

To stop it, set `"disabled": true` in the Mesh policy, stop the user service, or remove the key. One Gateway session is served at a time. If the computer with the files sleeps, the Gateway gives up after 20 seconds, and the link comes back by itself.

## How commands are contained

Each command runs in its own [Bubblewrap](https://github.com/containers/bubblewrap) sandbox, with limits set by systemd.

| A command | Detail |
| --- | --- |
| Sees | The granted folder at `/work`, `/usr`, any tool folders, and an empty `/tmp` of 256 MB. All but `/tmp` are read-only, unless a work area takes the writes to `/work` |
| Does not see | Your home folder, other folders, other programs, your settings and environment, files the client left open, or any network |
| Cannot find | Protected names, sockets and pipes in the granted folder. They are covered before it starts |
| Can use | 1 GB of memory and 128 processes, or the build limit and 512 processes with a work area, low processor priority and at most one hour. Four commands can run at once |
| Ends when | It finishes, its time is up, the client stops it, you end access, or Commander closes. Everything it started ends too |

If Bubblewrap is older than 0.12.0, or any part of the sandbox or its limits is missing, no command runs. Older versions have a [known flaw](https://github.com/containers/bubblewrap/security/advisories/GHSA-pxhw-h44j-8pfx).

## Known limits

- Protection by name cannot recognize a secret inside an ordinary file, or a hard link that gives a protected file an ordinary name.
- `verify-receipts` finds edits, removals and reordering. It cannot tell if lines were cut off the end, or if someone with this account rewrote the whole log. Keep a copy of the last hash somewhere else for that.
- Protected names are covered when a command starts. A protected file or socket created, renamed or moved into the folder while it runs is not covered.
- The program list says what a client may start, not everything that can happen inside. Programs such as `git`, `find` or a shell can start other programs from `/usr`. The sandbox is what contains them.
- The sandbox does not filter system calls. It can reach kernel features such as key storage, and a flaw in the Linux kernel could let a hostile program out, so do not run programs you believe are malicious.
- If you change the real folder after a command changed the same file, later commands keep seeing the command's version. Clear the work area to start from the real folder.
- A saved program is one that the commands made. Commander does not check what it does, and outside the sandbox it can do anything your account can. The review shows its size and SHA-256, not its contents.
- The disk limit is a check by Commander, not a hard quota.
- The client name in a receipt is what the client calls itself. Nothing verifies it.
- Any program running as the same account can already read the same files. This limits the client, not the account.
- The receipt log, the undo copies and the removed items grow for now. Changes stop at 10,000 undo copies.
- Only UTF-8 text files up to 2 MB can be edited. Storage that cannot swap two files in one step, such as some network folders, is refused.
- A program that has a file open keeps using it after the file is moved or removed, and can still write to it.
- Approved changes can still put harmful text in an ordinary script that you run later. Review changes to scripts with care.
- Linux 5.6 or newer is required. Commands also need Bubblewrap 0.12.0, systemd with a user session, and user namespaces. Other systems are not supported.

## Protocol

MCP 2026-07-28 (stateless), and the older `initialize` handshake for 2025-11-25 and 2025-06-18. The message layer is about 450 lines written here. The official Rust SDK, `rmcp`, also supports the new version, but it brings an async runtime that this program does not need while it only answers one client over standard input. Move to `rmcp` before adding any network transport.

## Build and test

```console
$ cargo test --locked
$ cargo clippy --locked --all-targets -- -D warnings
$ cargo build --locked --release
$ python3 -I mesh/test_link.py target/release/gc-commander
```

The tests start the real program and the real sandbox, and use made-up files only. They fail where the sandbox cannot run.
