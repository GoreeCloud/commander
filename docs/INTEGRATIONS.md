# Integrations

Internal revision rev.4 · Document edition 0.1.0 · Last edited 2026-12-23T22:05:38+00:00

| System | Role in Commander | State |
| --- | --- | --- |
| GoreeCloud UI | Look and accessibility of the desktop app | Not connected |
| Mesh | Lets approved clients on other devices use Commander's tools | Reading is on trial between two computers, for one folder and one person. Nothing can be changed through it. See [Reading through Mesh](../service/README.md#reading-through-mesh) |
| Identity | Signs in people and clients | Not connected. The device core trusts the account that starts it |
| Open Sync | Carries preferences between devices, never policies, receipts or credentials | Not connected |
| Wardveil | Security findings and release checks | Not connected |
| GoreeShield | Consent and privacy choices | Not connected. The policy file is the only consent record |

**AI clients:** the device core speaks MCP 2026-07-28, 2025-11-25 and 2025-06-18 over standard input and output. It is not tied to one AI provider, and nothing in it needs AI to work.

**Approvals:** the Mobile Commander app will show waiting changes and sign the owner's decision. Commander checks the signature. The app does not have this yet.

**Neighbors:** Mobile Commander owns phones, Server Tools owns server fleets, System Manager owns local monitoring, and UCLI owns general command-line tools. Commander does not take over their jobs.
