// Counts the daily reports of Sanderling. It keeps sums for each day, and nothing about any one
// report: no address, no time, no order. README.md has the whole story.

import { DurableObject } from "cloudflare:workers";
import { add, dayOf, emptyDay, read } from "./counts.js";

const LONGEST = 500;
const MOST_DAYS = 800;
const KEEP_STATS_FOR = 600; // seconds

/** There is one of these, which does one thing at a time, so that no report is lost. */
export class Counts extends DurableObject {
  constructor(state, env) {
    super(state, env);
    this.sql = state.storage.sql;
    this.sql.exec("CREATE TABLE IF NOT EXISTS days (day TEXT PRIMARY KEY, sums TEXT NOT NULL) WITHOUT ROWID");
  }

  count(report) {
    const day = dayOf(Date.now());
    const [row] = this.sql.exec("SELECT sums FROM days WHERE day = ?", day);
    const sums = row ? JSON.parse(row.sums) : emptyDay();
    add(sums, report);
    this.sql.exec("INSERT OR REPLACE INTO days VALUES (?, ?)", day, JSON.stringify(sums));
  }

  /** Only days that are over. While one goes on, its sums would show when somebody starts the browser. */
  stats() {
    const today = dayOf(Date.now());
    const rows = this.sql.exec("SELECT day, sums FROM days WHERE day < ? ORDER BY day DESC LIMIT ?", today, MOST_DAYS);
    const days = [...rows].map(({ day, sums }) => ({ day, ...JSON.parse(sums) })).reverse();
    return { through: dayOf(Date.now() - 24 * 3600 * 1000), days };
  }
}

const answer = (status, text) => new Response(text, { status });

async function count(request, env) {
  // Pages in other browsers cannot send this without asking first, and get no permission.
  if (request.headers.get("content-type") !== "application/json") return answer(415, "not a report\n");
  if (Number(request.headers.get("content-length")) > LONGEST) return answer(413, "not a report\n");
  // Against floods. Cloudflare counts this in memory for a minute, and it is written nowhere.
  const from = request.headers.get("cf-connecting-ip") ?? "";
  const { success } = await env.LIMIT.limit({ key: from });
  if (!success) return answer(429, "too many reports\n");
  const text = await request.text();
  const report = text.length <= LONGEST ? read(text) : null;
  if (!report) return answer(400, "not a report\n");
  await env.COUNTS.getByName("all").count(report);
  return new Response(null, { status: 204 });
}

async function stats(request, env, context) {
  const key = new URL("/v1/stats", request.url).href;
  const kept = await caches.default.match(key);
  if (kept) return kept;
  const response = Response.json(await env.COUNTS.getByName("all").stats(), {
    headers: {
      "access-control-allow-origin": "*",
      "cache-control": `public, max-age=${KEEP_STATS_FOR}`,
    },
  });
  context.waitUntil(caches.default.put(key, response.clone()));
  return response;
}

export default {
  async fetch(request, env, context) {
    const { pathname } = new URL(request.url);
    if (pathname === "/v1/report" && request.method === "POST") return count(request, env);
    if (pathname === "/v1/stats" && request.method === "GET") return stats(request, env, context);
    if (pathname === "/") return Response.redirect("https://sanderlingbrowser.com/stats", 302);
    return answer(404, "nothing here\n");
  },
};
