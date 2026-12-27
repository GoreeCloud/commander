# Merging with approval on your phone

Internal revision rev.2 · Document edition 0.1.0 · Last edited 2026-12-27T08:00:00+00:00

`gc-merge` lets an AI client ask to merge one pull request on GitHub. Nothing is merged until you approve exactly that version on your phone. It is a development preview: tested against a made-up GitHub, and not used anywhere yet. The phone screens are still to be built in [Mobile Commander](https://github.com/GoreeCloud/mobile-commander).

It is a separate program, so [Commander](../service/README.md) itself still needs no network. It reuses Commander's protocol, receipts and signature check. `curl` makes the connection to GitHub.

## The policy

```json
{
  "schema": 1,
  "device_label": "Example computer",
  "token_file": "/home/example/.config/gc-commander/github-merge-key",
  "approvers": [{"name": "phone", "key": "<PUBLIC KEY IN HEXADECIMAL>"}],
  "grants": [
    {
      "id": "garden",
      "repository": "Example/garden",
      "guard": ["scripts/"],
      "expires_at": "2026-12-31T00:00:00Z"
    }
  ]
}
```

- Only projects in this list can be merged into, only on `main` unless you name another `branch`, and for 90 days at most.
- `method` is `merge` or `squash`. Both leave the main version with exactly the files that were tested.
- `guard` names files and folders that decide how the project is tested. `.github/` always counts. The phone warns about changes there and asks twice.
- `publishes` is for a project from which Cloudflare Pages builds a website, such as `{"address": "www.example.com", "preview": "garden.pages.dev"}`. The phone then says that the merge also publishes, and links to the finished version. Such a pull request can be asked for only if Cloudflare built it, because otherwise the merge would not reach the website.
- `token_file` holds the key for GitHub and nothing else. Only your account may be able to read it. Limit the key to these projects, give it an end date, and allow it to read pull requests, checks and commit statuses and to write contents. Writing contents also allows pushing to branches that are not protected.
- `"disabled": true` stops everything at once. The file is read again for every request.

```console
$ gc-merge check-policy policy.json
$ gc-merge serve --policy policy.json --receipts receipts.jsonl --changes merges
$ gc-merge serve --policy policy.json --receipts receipts.jsonl --changes merges --as approver
```

The first `serve` answers an AI client. The second answers your phone. Neither can use the other's tools. [mesh/link.sh](../service/mesh/link.sh) can carry both to another computer, the same way as for Commander.

## What must be true before anything is merged

- The pull request is open, not a draft, goes into the right branch and has no conflict.
- It contains the newest main version, so the result is what the tests ran on.
- GitHub itself requires at least one test for that branch, each required test passed, and no other test failed or is still running.

A request that does not meet this is refused, and the AI is told why. The same is checked again after your approval, right before the merge. If a new commit, a new main version or a failed test came in between, nothing is merged and the approval is used up.

## What your phone signs

A text with one fact on each line: the project, the number, the title, the exact commit, the exact main version, the way it is merged, whether it is public, and the SHA-256 of the test results and of the changed files. Two lines follow, `decision:` and `until:`. The first line differs from Commander's text, so an approval for a file can never merge anything.

- An approval counts once, for one version, for five minutes at most.
- GitHub is told the exact commit and refuses if the pull request has moved on.
- After the merge the new main version is compared with what was tested. `as_tested` says whether they are equal, or nothing if GitHub did not answer.
- If the answer to a merge gets lost, the program asks GitHub what happened. It never sends the merge again.

## What it cannot do

- It has no code to push, delete, release, or change settings.
- It believes GitHub about the test results. Anyone who can write test results in a project can fake them.
- The names and lines of changed files come from GitHub too. Lines that are too long to carry, and files that are not text, are marked as unseen.
- It cannot stop someone who has another login for GitHub. Protect the branch, and keep strong logins away from AI clients.

## Build and test

```console
$ cargo test --locked
$ cargo clippy --locked --all-targets -- -D warnings
```

The tests need `curl` and OpenSSL. They never contact GitHub.
