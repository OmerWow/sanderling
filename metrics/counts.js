// What a report may say, and how the reports of a day are added up.

const SYSTEMS = ["windows", "macos", "linux"];
const FLAGS = ["daily", "monthly", "new", "day7", "day30"];
const KEYS = [...FLAGS, "platform", "version"];
const VERSION = /^\d{1,3}\.\d{1,3}\.\d{1,3}(-(preview|beta|rc)\.\d{1,3})?$/;
// More of them on one day would be made up.
const MOST_VERSIONS = 40;

/** The report in this text, or null if it says anything else than it should, or more. */
export function read(text) {
  let report;
  try {
    report = JSON.parse(text);
  } catch {
    return null;
  }
  if (report === null || typeof report !== "object" || Array.isArray(report)) return null;
  const isRight =
    Object.keys(report).length === KEYS.length &&
    FLAGS.every((flag) => typeof report[flag] === "boolean") &&
    report.daily &&
    !(report.new && (report.day7 || report.day30)) &&
    !(report.day7 && report.day30) &&
    SYSTEMS.includes(report.platform) &&
    typeof report.version === "string" &&
    VERSION.test(report.version);
  return isRight ? report : null;
}

export function emptyDay() {
  return { daily: 0, monthly: 0, new: 0, day7: 0, day30: 0, platforms: {}, versions: {} };
}

/** Adds a report to the sums of its day. Which system has which version is not kept. */
export function add(sums, report) {
  for (const flag of FLAGS) sums[flag] += Number(report[flag]);
  sums.platforms[report.platform] = (sums.platforms[report.platform] ?? 0) + 1;
  const isKnown = Object.hasOwn(sums.versions, report.version);
  const hasRoom = Object.keys(sums.versions).length < MOST_VERSIONS;
  const version = isKnown || hasRoom ? report.version : "other";
  sums.versions[version] = (sums.versions[version] ?? 0) + 1;
}

/** The day in UTC, such as "2026-12-28". */
export function dayOf(time) {
  return new Date(time).toISOString().slice(0, 10);
}
