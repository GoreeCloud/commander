# Commands with approval on your phone

Internal revision rev.1 · Document edition 0.1.0 · Last edited 2026-12-25T16:20:00+00:00

`gc-run` lets an AI client ask for one exact command that [Commander's sandbox](../service/README.md#how-commands-are-contained) cannot run, such as sending commits to a server or restarting a service. Nothing runs until you approve exactly that command on your phone. It is a development preview, and not used anywhere yet. The phone pages are still to be built in [Mobile Commander](https://github.com/GoreeCloud/mobile-commander).

It is a separate program, so Commander itself never runs anything outside its sandbox. It reuses Commander's protocol, receipts and signature check.

**An approved command runs as your account.** It can do what you can do, except use administrator rights. Read it as you would before pressing Enter.

## The policy

```json
{
  "schema": 1,
  "device_label": "Example computer",
  "approvers": [{"name": "phone", "key": "<PUBLIC KEY IN HEXADECIMAL>"}],
  "grants": [
    {
      "id": "garden",
      "folder": "/home/example/garden",
      "place": "Home / garden",
      "commands": [
        {
          "program": "/usr/bin/git",
          "words": ["push", "origin"],
          "more": true,
          "title": "Send commits to the server",
          "can": "use the internet and your Git sign-in"
        }
      ],
      "anything": false,
      "expires_at": "2026-12-31T00:00:00Z"
    }
  ]
}
```

- `commands` lists what may be asked for. `title`, `can`, `undo` and `affects` are your words. The phone shows them, so the AI cannot dress a command up. Its own reason is shown apart from them, as not checked.
- `words` must come first, exactly as written. With `more`, others may follow. If one of those is more than a plain name, such as `--force` or `+main`, the phone asks twice.
- `"care": true` makes the phone always ask twice.
- `"anything": true` allows asking for any other program by its full path. The phone calls it "Run a program" and always asks twice.
- `environment` adds settings for the commands. `PATH`, `HOME` and names that start with `LD_` are not accepted.
- A grant lasts 90 days at most. `"disabled": true` stops everything at once, also what runs. The file is read again for every request, and twice a second while a command runs.

```console
$ gc-run check-policy /full/path/policy.json
$ gc-run serve --policy /full/path/policy.json --receipts /full/path/receipts.jsonl --changes /full/path/runs
$ gc-run serve --policy /full/path/policy.json --receipts /full/path/receipts.jsonl --changes /full/path/runs --as approver
```

The first `serve` answers an AI client. The second answers your phone. Neither can use the other's tools. [mesh/link.sh](../service/mesh/link.sh) can carry both to another computer, the same way as for Commander.

## What your phone signs

A text with one fact on each line: the program and every word after it, the folder, the time limit, your words about it, the AI's reason, whether it needs care, and a number that is used once. Two lines follow, `decision:` and `until:`. The first line differs from Commander's other texts, so an approval for a file or a merge can never run anything.

- An approval counts once, for one command, for five minutes at most. A request lapses after an hour.
- If your list, the folder or the program changed after the request, it has to be asked again.
- Characters that you could not see, or that change the order of others, are refused.
- To turn down a command that already runs means to stop it. The key that needs no fingerprint can do that, and can never start one.

## How it runs

- No shell is involved. Every word reaches the program exactly as shown.
- It runs in a unit of its own under your systemd, with limits on time, memory and processes. A lost connection does not cut it off in the middle.
- When it ends, or is stopped, whatever it started ends too.
- It gets a known, small environment and no input. A program that asks a question gets no answer.
- The first 4 MB of what it writes are kept, and the last 64 KB. The AI can read that, and the phone shows the end.

## What it cannot do

- **It approves the command, not the files that the command reads.** Git hooks, a Makefile or a script can change what a command does. Do not let the same AI change such files without your review.
- What a command writes goes to the AI. Do not allow commands that print passwords or keys.
- It cannot take back what a command did.
- Someone who already controls your account needs none of this.

## Build and test

```console
$ cargo test --locked
$ cargo clippy --locked --all-targets -- -D warnings
```

The tests need systemd and OpenSSL. They run real commands, in made-up folders only.
