# Security

Sanderling is an early preview. Nobody outside the project has reviewed its security. On Windows and Linux, pages run in a sandbox, which is new and does not cover drawing and video. The Mac download is still 0.1.0-preview.4, which has no sandbox and lacks the newest security fix. Only the copy from the Windows setup program updates itself. Do not use it for banking, passwords or anything private.

## Reporting a problem

Please report it [privately on GitHub](../../security/advisories/new), not in a public issue. Say which version you have, what an attacker could do, and how to see it happen. A small page that shows it helps most.

Only the newest preview gets fixes. If the problem is in Servo itself, please report it [to Servo](https://github.com/servo/servo/security) as well.

A way for a page to run code or read files is worth a report on every system, and so is a way out of the sandbox.
