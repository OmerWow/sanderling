# Counting users

How Sanderling knows how many people use it, without knowing who they are. The idea is from
[Brave](https://brave.com/blog/100m-mau/): the computer of the user remembers whether it has been
counted, so nobody else has to.

## What the browser does

On the first press of a key or a mouse button on a day (in UTC), `src/usage.rs` sends this to
`https://metrics.sanderlingbrowser.com/v1/report`, and tries again after half an hour if that fails:

| Field | |
|---|---|
| `daily` | always true |
| `monthly` | the first report of the calendar month |
| `new` | the first report ever, of a copy that has not been in use before |
| `day7`, `day30` | the first report was exactly 7 or 30 days ago |
| `platform` | `windows`, `macos` or `linux` |
| `version` | such as `0.1.0-preview.10` |

The request has no cookies, and the same headers from everybody. The dates behind it stay on the
computer, in `usage.json` in the data folder: the day of the first report and that of the last.

Before the first report, a note in the window tells the user, with a button to turn it off. The switch
is also in the settings, and is `"usage_report": false` in `settings.json`.

These do not report:

- private windows, agents (`--mcp`, `--read`), and starts with `--measure`, `--pdf`, `--left-monitor`,
  `--allow-ads` or `--extension`
- builds without `SANDERLING_RELEASE`, the version, in the environment of the compiler. Only builds for
  people to download have it, and the packaging scripts stop without it.
- wherever `CI` is set, or `SANDERLING_USAGE` is `0`. **Set that for every test of a release build.**

## What the server does

`worker.js` runs on Cloudflare Workers. It takes a report only if it says exactly the above, and adds
it to the sums of the day in one Durable Object, a small database. No single report is kept, nor which
system has which version. `/v1/stats` gives out the sums of the days that are over; those of the
current day would show when somebody starts the browser.

What else is known there:

- To slow down made-up reports, each network address may send 20 a minute. Cloudflare counts that in
  memory; the worker writes it nowhere. The worker's logs are off.
- Cloudflare keeps the network address, the time and the path of requests to every site it serves, and
  shows them to the owner of the account for 31 days (`httpRequestsAdaptiveGroups`). That cannot be
  turned off. They are not used for the numbers, and have nothing of what a report says. Only a relay
  that somebody else runs ([Oblivious HTTP](https://www.rfc-editor.org/rfc/rfc9458.html)) would end
  that.
- Cloudflare can bring back the database as it was at any time of the last 30 days, which shows how the
  sums grew.

## What the numbers mean

- Active in a day: the sum of `daily`. In a calendar month: the sum of `monthly`.
- Back after 30 days: the sum of `day30` over 30 days, divided by the sum of `new` 30 days earlier. The
  same goes for 7 days.
- They are copies, not people. Several computers, a new installation, reports that are turned off or
  never arrive, and made-up reports all change them. A report whose answer gets lost counts twice.

## Changing it

`node --test metrics/counts.test.js` checks what is taken and how it is added up. `npx wrangler deploy`
in this folder publishes the worker. `stats.html` is the page https://sanderlingbrowser.com/stats and
is published with the website. A field that is new needs a change here first, because the server
refuses what it does not know, and one on that page, which says what is sent.
