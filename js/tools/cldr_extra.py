#!/usr/bin/env python3
"""Makes crates/j8builtins/src/intl/cldr.bin: texts of the Unicode Common Locale Data
Repository that icu4x does not carry (date patterns by skeleton, interval patterns, units,
names of calendars, of date fields and of the parts of a day, plural rules, names of time zones, the texts of ranges and of NaN).

usage: cldr_extra.py FOLDER OUT
FOLDER holds the npm packages cldr-{bcp47,core,dates-full,numbers-full,units-full,localenames-full},
unpacked, of the release that icu4x is made from (49.1.0 with icu4x 2.4).

The file, all numbers little-endian:
  u32 keys, u32 strings, u32 locales
  keys:    (keys + 1) x u32 offsets, then the texts, sorted
  strings: (strings + 1) x u32 offsets, then the texts
  locales: u16 name (a string), u16 parent (a locale, 0xffff: none), u32 end of its entries; sorted by name
  entries: u16 key, u16 string; sorted by key in each locale; only what differs from the parent
"""
import json, os, re, struct, sys

UNITS = """acre bit byte celsius centimeter day degree fahrenheit fluid-ounce foot gallon gigabit gigabyte gram hectare
hour inch kilobit kilobyte kilogram kilometer liter megabit megabyte meter microsecond mile mile-scandinavian milliliter
millimeter millisecond minute month nanosecond ounce percent petabyte pound second stone terabit terabyte week yard year""".split()
WIDTHS = ("long", "short", "narrow")
FIELDS = {"era": "era", "year": "year", "quarter": "quarter", "month": "month", "week": "weekOfYear", "weekday": "weekday",
          "day": "day", "dayperiod": "dayPeriod", "hour": "hour", "minute": "minute", "second": "second", "zone": "timeZoneName"}
CALENDARS = {"gregorian": "gregory", "ethiopic-amete-alem": "ethioaa"}
SKELETON = re.compile("[GyMdEhHKkmsvzB]+")

def main(folder, out):
    core = lambda name: json.load(open(f"{folder}/cldr-core/supplemental/{name}.json"))["supplemental"]
    parents = core("parentLocales")["parentLocales"]["parentLocale"]
    base = f"{folder}/cldr-dates-full/main"
    names = sorted(os.listdir(base))
    known = set(names)

    def load(package, loc, file, *path):
        try:
            x = json.load(open(f"{folder}/cldr-{package}-full/main/{loc}/{file}.json"))["main"][loc]
        except FileNotFoundError:
            return {}
        for p in path:
            x = x.get(p, {})
        return x

    def parent(loc):
        if loc == "und":
            return None
        while True:
            loc = parents.get(loc) or (loc.rsplit("-", 1)[0] if "-" in loc else "und")
            if loc in known:
                return loc

    periods = core("dayPeriods")["dayPeriodRuleSet"]

    def texts(loc):
        r = {}
        g = load("dates", loc, "ca-gregorian", "dates", "calendars", "gregorian")
        f = g["dateTimeFormats"]
        for k, v in f["availableFormats"].items():
            if SKELETON.fullmatch(k):
                r["a/" + k] = v
        for k, v in f["appendItems"].items():
            r["+/" + k] = v
        for k, v in f["intervalFormats"].items():
            if k == "intervalFormatFallback":
                r["if"] = v
            elif SKELETON.fullmatch(k):
                for field, pattern in v.items():
                    if len(field) == 1:
                        r[f"i/{k}/{field}"] = pattern
        plain = lambda x: x if isinstance(x, str) else x["_value"]
        for style in ("full", "long", "medium", "short"):
            r["d/" + style] = plain(g["dateFormats"][style])
            r["t/" + style] = plain(g["timeFormats"][style])
            r["g/" + style] = plain(f[style])
            r["G/" + style] = plain(g["dateTimeFormats-atTime"]["standard"][style])
        for width in ("wide", "abbreviated", "narrow"):
            if "noon" in g["dayPeriods"]["format"][width]:
                r["B/" + width + "/noon"] = g["dayPeriods"]["format"][width]["noon"]
            for k, v in g["dayPeriods"]["format"][width].items():
                if k[-1].isdigit():
                    r[f"B/{width}/{k}"] = v
        place = loc
        while place and place not in periods:
            place = parent(place)
        rules = periods[place] if place and place != "und" else None
        if rules:
            hour = lambda x: int(x.split(":")[0])
            at = [""] * 24
            for name, rule in rules.items():
                if "_from" in rule:
                    first, last = hour(rule["_from"]), hour(rule["_before"])
                    for h in range(first, last if last > first else last + 24):
                        at[h % 24] = name
            r["B/hours"] = " ".join(at)
        for k, v in load("dates", loc, "dateFields", "dates", "fields").items():
            name, _, width = k.partition("-")
            if name in FIELDS and width in ("", "short", "narrow") and "displayName" in v:
                r[f"f/{width or 'long'}/{FIELDS[name]}"] = v["displayName"]
        zero = load("dates", loc, "timeZoneNames", "dates", "timeZoneNames").get("gmtZeroFormat")
        if zero:
            r["zone/zero"] = zero
        n = load("numbers", loc, "numbers", "numbers")
        native = n.get("otherNumberingSystems", {}).get("native")
        if native:
            r["n/native"] = native
        system = n.get("defaultNumberingSystem", "latn")
        symbols = n.get(f"symbols-numberSystem-{system}", {})
        for k in ("nan", "approximatelySign", "exponential"):
            if k in symbols:
                r["n/" + k] = symbols[k]
        if n:
            r["n/range"] = n[f"miscPatterns-numberSystem-{system}"]["range"]
        for k, v in load("localenames", loc, "localeDisplayNames", "localeDisplayNames", "types", "calendar").items():
            if isinstance(v, str) and "-alt-" not in k and "-menu" not in k:
                r["c/" + CALENDARS.get(k, k)] = v
        units = load("units", loc, "units", "units")
        for width in WIDTHS:
            u = units.get(width, {})
            if not u:
                continue
            r[f"u/{width}/per"] = u["per"]["compoundUnitPattern"]
            for name, v in u.items():
                unit = name.partition("-")[2]
                first, _, second = unit.partition("-per-")
                if first not in UNITS or (second and second not in UNITS):
                    continue
                for k, pattern in v.items():
                    if k.startswith("unitPattern-count-"):
                        r[f"u/{width}/{unit}/{k[18:]}"] = pattern
                    elif k == "perUnitPattern":
                        r[f"u/{width}/{unit}/per"] = pattern
        return r

    data = {loc: texts(loc) for loc in names}
    # Which clock a region uses, the usual one first: "|US:hB h H|"
    hours = core("timeData")["timeData"]
    for region, clocks in hours.items():
        data["und"]["hours/" + region.replace("_", "-")] = clocks["_preferred"] + " " + clocks["_allowed"]
    # The plural rules of languages for which icu4x may have none.
    for file, kind in ("plurals", "cardinal"), ("ordinals", "ordinal"):
        for language, rules in core(file)[f"plurals-type-{kind}"].items():
            for name, rule in rules.items():
                rule = rule.split("@")[0].strip()
                if rule:
                    data["und"][f"p/{kind}/{language}/{name[17:]}"] = rule
    # Other names of time zones in the extension "tz" of a language tag.
    for name, zone in json.load(open(f"{folder}/cldr-bcp47/bcp47/timezone.json"))["keyword"]["u"]["tz"].items():
        if isinstance(zone, dict):
            if "_preferred" in zone:
                data["und"]["tz/" + name] = zone["_preferred"]
            for alias in zone.get("_alias", "").lower().split():
                if re.fullmatch("[a-z0-9]{3,8}(-[a-z0-9]{3,8})*", alias) and alias != name:
                    data["und"]["tz/" + alias] = zone.get("_preferred", name)
    # What a language lacks and its parent has must not come from the parent: an empty text says so.
    own = {}
    for loc in names:
        p = data[parent(loc)] if parent(loc) else {}
        own[loc] = {k: v for k, v in data[loc].items() if p.get(k) != v} | {k: "" for k in p if k not in data[loc] and not k.startswith(("c/", "f/", "n/", "p/", "tz/", "hours/"))}
    names = [loc for loc in names if own[loc] or any(parent(x) == loc for x in names)]
    keys = sorted({k for r in own.values() for k in r})
    strings = sorted({v for r in own.values() for v in r.values()} | set(names))
    assert len(keys) < 0xffff and len(strings) < 0xffff
    key_at, string_at, locale_at = ({x: i for i, x in enumerate(l)} for l in (keys, strings, names))

    def table(texts):
        blobs = [t.encode() for t in texts]
        at, offsets = 0, [0]
        for b in blobs:
            at += len(b)
            offsets.append(at)
        return struct.pack(f"<{len(offsets)}I", *offsets) + b"".join(blobs)

    heads, entries, end = [], [], 0
    for loc in names:
        r = own[loc]
        end += len(r)
        up = parent(loc)
        heads.append(struct.pack("<HHI", string_at[loc], locale_at[up] if up else 0xffff, end))
        entries += [struct.pack("<HH", key_at[k], string_at[r[k]]) for k in sorted(r)]
    blob = struct.pack("<III", len(keys), len(strings), len(names)) + table(keys) + table(strings) + b"".join(heads) + b"".join(entries)
    open(out, "wb").write(blob)
    print(len(keys), "keys,", len(strings), "strings,", len(names), "locales,", len(entries), "entries,", len(blob), "bytes")

main(*sys.argv[1:])
