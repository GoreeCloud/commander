# Changing a domain or a website with approval on your phone

Internal revision rev.1 · Document edition 0.1.0 · Last edited 2026-12-27T08:00:00+00:00

`gc-web` lets an AI client ask to change one DNS record at Porkbun, or to go back to an earlier version of a website at Cloudflare Pages. Nothing changes until you approve exactly that on your phone. It is a development preview: tested against made-up services, and not used anywhere yet. The phone screens belong to [Mobile Commander](https://github.com/GoreeCloud/mobile-commander).

It is a separate program, so [Commander](../service/README.md) itself still needs no network. It reuses Commander's protocol, receipts and signature check, and the [merge program's](../merge/README.md) way to reach the internet with `curl`.

To publish something new on a website that is built from a project on GitHub, merge it there. The merge program does that, also with your approval.

## The policy

```json
{
  "schema": 1,
  "device_label": "Example computer",
  "approvers": [{"name": "phone", "key": "<PUBLIC KEY IN HEXADECIMAL>"}],
  "domains": [
    {
      "id": "home",
      "domain": "example.com",
      "keys_file": "/home/example/.config/gc-web/porkbun.json",
      "careful": ["login.example.com"],
      "expires_at": "2026-12-31T00:00:00Z"
    }
  ],
  "sites": [
    {
      "id": "garden",
      "site": "example-garden",
      "keys_file": "/home/example/.config/gc-web/cloudflare.json",
      "expires_at": "2026-12-31T00:00:00Z"
    }
  ]
}
```

- Only the domains and websites in this list can be changed, for 90 days at most.
- `careful` names what something important needs, such as your sign-in page. The phone asks twice about these.
- The Porkbun file is `{"api_key": "…", "secret_api_key": "…"}`. The Cloudflare file is `{"account_id": "…", "api_token": "…"}`, with a key that may edit Pages. Only your account may be able to read them.
- `"disabled": true` stops everything at once. The file is read again for every request.

```console
$ gc-web check-policy policy.json
$ gc-web serve --policy policy.json --receipts receipts.jsonl --changes requests
$ gc-web serve --policy policy.json --receipts receipts.jsonl --changes requests --as approver
```

The first `serve` answers an AI client. The second answers your phone. Neither can use the other's tools.

## What can be asked for

- **DNS:** add, change or remove one record of type A, AAAA, ALIAS, CAA, CNAME, MX, SRV or TXT. The value must fit its type. Name server records cannot be changed at all, because a mistake there takes the whole domain down.
- **Website:** make one earlier version live. It must be a finished version of the real website, not a preview.

The request names why a change deserves a second thought: it removes something, it is about mail, it is about the domain itself, it covers many names at once, it decides who may issue certificates, or you listed the name.

## What happens after you approve

1. The approval is used up. It counts once, for five minutes at most.
2. The service is asked again. If a record with that name, or the live website, is no longer what you saw, nothing is changed.
3. For DNS, every record of the domain is saved in `copies` first. Porkbun then checks whether it is ready and tries the change without making it. If any of this fails, nothing is changed.
4. The change is sent once. If the answer gets lost, the program looks at what is there and never sends it again.
5. The result is read back. `checked` says whether it is exactly what you approved, or nothing if the service does not show it yet.

## What your phone signs

A text with one fact on each line. The first line says whether it is about a domain or a website, so an approval of one kind can never count for another. Two lines follow, `decision:` and `until:`.

## What it cannot do

- It has no code to buy, move, unlock or delete a domain, to change its name servers, or to publish or delete a website.
- The keys can do more than this program does. It cannot stop someone who has them, or another login.
- It does not put a copy back by itself. Ask for the opposite change, or use the file in `copies`.
- A change to DNS takes as long to reach everyone as the old `ttl` says.

## Build and test

```console
$ cargo test --locked
$ cargo clippy --locked --all-targets -- -D warnings
```

The tests need `curl` and OpenSSL. They never contact Porkbun or Cloudflare.
