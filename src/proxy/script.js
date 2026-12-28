// What a script that chooses the proxy can call, see
// https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/Proxy_servers_and_tunneling/Proxy_Auto-Configuration_PAC_file
"use strict";

// Runs the script for each `[url, host, names]`. `names` has the addresses that it needed before.
// The script cannot look them up itself: it stops at a new one, and starts again once it is there.
var sanderlingAnswer = (() => {
  const { stringify } = JSON;
  let names = {};
  let missing = null;
  let own = "127.0.0.1";

  const isIpv4 = (text) => /^(\d{1,3})(\.\d{1,3}){3}$/.test(text) && text.split(".").every((part) => part < 256);
  const isIp = (text) => isIpv4(text) || text.includes(":");
  const addresses = (host) => {
    host = String(host).toLowerCase();
    if (isIp(host)) return [host];
    if (Object.hasOwn(names, host)) return names[host];
    missing ??= host;
    throw new Error("Its address is not known yet.");
  };
  const number = (address) => address.split(".").reduce((all, part) => all * 256 + Number(part), 0);

  // The 128 bits of an IPv6 address.
  const bits = (address) => {
    if (isIpv4(address)) return (0xffffn << 32n) | BigInt(number(address));
    const [start, end] = address.split("::").map((half) => (half ? half.split(":") : []));
    const zeros = end === undefined ? [] : Array(8 - start.length - end.length).fill("0");
    return [...start, ...zeros, ...(end ?? [])].reduce((all, part) => (all << 16n) | BigInt(`0x${part}`), 0n);
  };

  const patterns = new Map();
  const weekdays = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
  const months = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
  // The parts of the current time, by their names in `Date`.
  const clock = (args) => {
    const isGmt = args.at(-1) === "GMT";
    const now = new Date();
    return [isGmt ? args.slice(0, -1) : args, (part) => now[`get${isGmt ? "UTC" : ""}${part}`]()];
  };
  // The end can come before the start, as from Friday to Monday.
  const isBetween = (start, now, end) =>
    start <= end ? start <= now && now <= end : now >= start || now <= end;

  Object.assign(globalThis, {
    isPlainHostName: (host) => !host.includes(".") && !host.includes(":"),
    dnsDomainIs: (host, domain) => host.toLowerCase().endsWith(domain.toLowerCase()),
    localHostOrDomainIs: (host, name) => host === name || name.startsWith(`${host}.`),
    dnsDomainLevels: (host) => host.split(".").length - 1,
    convert_addr: (address) => number(address) >>> 0,
    dnsResolve: (host) => addresses(host).find(isIpv4) ?? null,
    dnsResolveEx: (host) => addresses(host).join(";"),
    isResolvable: (host) => addresses(host).some(isIpv4),
    isResolvableEx: (host) => addresses(host).length > 0,
    myIpAddress: () => own,
    myIpAddressEx: () => own,
    getClientVersion: () => "1.0",
    alert: () => {},
    isInNet(host, network, mask) {
      const address = addresses(host).find(isIpv4);
      if (!address || !isIpv4(network) || !isIpv4(mask)) return false;
      return (number(address) & number(mask)) === (number(network) & number(mask));
    },
    isInNetEx(host, prefix) {
      const [network, length] = prefix.split("/");
      return addresses(host).some((address) => {
        if (isIpv4(address) !== isIpv4(network)) return false;
        const rest = BigInt((isIpv4(network) ? 32 : 128) - Number(length));
        return bits(address) >> rest === bits(network) >> rest;
      });
    },
    sortIpAddressList: (list) =>
      list.split(";").sort((a, b) => a.includes(":") === b.includes(":") ? (bits(a) < bits(b) ? -1 : 1) : a.includes(":") ? -1 : 1).join(";"),
    shExpMatch(text, pattern) {
      let expression = patterns.get(pattern);
      if (!expression) {
        const source = String(pattern).replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*+/g, ".*").replace(/\?/g, ".");
        expression = new RegExp(`^${source}$`, "s");
        patterns.set(pattern, expression);
      }
      return expression.test(text);
    },
    weekdayRange(...all) {
      const [args, get] = clock(all);
      const [start, end = start] = args.map((day) => weekdays.indexOf(String(day).toUpperCase()));
      return start >= 0 && end >= 0 && isBetween(start, get("Day"), end);
    },
    dateRange(...all) {
      const [args, get] = clock(all);
      // Days, months and years are told apart by what they look like. The larger part comes first.
      const read = (values) => {
        let [at, now] = [0, 0];
        for (const [part, weight] of [["FullYear", 512], ["Month", 32], ["Date", 1]]) {
          const value = values.find((value) =>
            part === "Month" ? typeof value === "string" : typeof value === "number" && value > 31 === (part === "FullYear"));
          if (value === undefined) continue;
          at += weight * (part === "Month" ? months.indexOf(value.toUpperCase()) : value);
          now += weight * get(part);
        }
        return [at, now];
      };
      if (args.length % 2) {
        const [at, now] = read(args);
        return at === now;
      }
      const [[start, now], [end]] = [read(args.slice(0, args.length / 2)), read(args.slice(args.length / 2))];
      return isBetween(start, now, end);
    },
    timeRange(...all) {
      const [args, get] = clock(all);
      if (args.length === 1) return get("Hours") === args[0];
      const half = args.length / 2;
      const seconds = ([hours, minutes, seconds], rest) => hours * 3600 + (minutes ?? rest) * 60 + (seconds ?? rest);
      const now = seconds([get("Hours"), get("Minutes"), get("Seconds")]);
      return isBetween(seconds(args.slice(0, half), 0), now, seconds(args.slice(half), 59));
    },
  });

  const ask = ([url, host, known]) => {
    names = known;
    missing = null;
    try {
      // By name, as one that is declared with `const` is not a property.
      const choose = typeof FindProxyForURLEx === "function" ? FindProxyForURLEx : FindProxyForURL;
      const result = choose(url, host);
      // The script may have caught the error and gone on.
      if (missing !== null) return { name: missing };
      return { result: result == null ? "" : String(result) };
    } catch (error) {
      return missing !== null ? { name: missing } : { error: String(error) };
    }
  };
  return (questions, address) => {
    own = address;
    return stringify(questions.map(ask));
  };
})();
