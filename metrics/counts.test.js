// node --test metrics/

import assert from "node:assert/strict";
import { test } from "node:test";
import { add, dayOf, emptyDay, read } from "./counts.js";

const report = {
  daily: true, monthly: false, new: false, day7: false, day30: false,
  platform: "windows", version: "0.1.0-preview.10",
};
const reads = (change) => read(JSON.stringify({ ...report, ...change })) !== null;

test("takes only what a report may say", () => {
  assert.ok(reads({}));
  assert.ok(reads({ version: "1.0.0", platform: "macos", monthly: true, day30: true }));
  for (const wrong of [
    { id: "3f2a" }, { daily: false }, { monthly: 1 }, { platform: "Windows 11" }, { version: "0.1.0-you-lose" },
    { version: "0.1.0\n" }, { new: true, day7: true }, { day7: true, day30: true }, { version: undefined },
  ]) assert.ok(!reads(wrong), JSON.stringify(wrong));
  for (const text of ["", "null", "[]", "1", "{"]) assert.equal(read(text), null);
});

test("adds up", () => {
  const sums = emptyDay();
  add(sums, report);
  add(sums, { ...report, monthly: true, new: true, platform: "linux" });
  assert.deepEqual(sums, {
    daily: 2, monthly: 1, new: 1, day7: 0, day30: 0,
    platforms: { windows: 1, linux: 1 }, versions: { "0.1.0-preview.10": 2 },
  });
  for (let number = 0; number < 100; number++) add(sums, { ...report, version: `9.9.${number}` });
  assert.equal(Object.keys(sums.versions).length, 41);
  assert.equal(sums.versions.other, 61);
});

test("days are those of UTC", () => {
  assert.equal(dayOf(Date.UTC(2026, 11, 31, 23, 59, 59)), "2026-12-31");
});
