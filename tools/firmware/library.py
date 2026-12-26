"""Builds the device library of Skylight Control from public sources.

    python -I tools/firmware/library.py <folder for the sources> crates/hardware/data

Sources that are not in the folder yet are fetched into it. An empty folder outside of the
repository brings everything up to date. Sources are read as text and never run. A device gets into the library only if all parts of its source agree on it.
"""
import collections
import json
import math
import pathlib
import re
import sys
import tarfile
import urllib.request
import zlib
from concurrent.futures import ThreadPoolExecutor

SOURCES = {
    "openrazer": "https://github.com/openrazer/openrazer (GPL-2.0, only facts are taken)",
    "via": "https://github.com/the-via/keyboards (GPL-3.0)",
    "via-reader": "https://github.com/the-via/reader (GPL-3.0)",
    "via-app": "https://github.com/the-via/app (GPL-3.0)",
    "sharkfin": "https://github.com/dniminenn/sharkfin (GPL-3.0)",
}


def fetch(root, name):
    if (root / name).exists():
        return
    repository = SOURCES[name].split()[0].removeprefix("https://github.com/")
    with urllib.request.urlopen(f"https://codeload.github.com/{repository}/tar.gz/HEAD", timeout=60) as web:
        with tarfile.open(fileobj=web, mode="r|gz") as files:
            for f in files:
                # Everything is in one folder that is named after the version.
                f.name = f.name.partition("/")[2]
                if f.isfile() and f.name.endswith((".c", ".h", ".py", ".json", ".ts")):
                    files.extract(f, root / name, filter="data")


def save(folder, name, source, columns, rows):
    head = f"# Made by tools/firmware/library.py from {SOURCES[source]}\n# {' '.join(columns)}\n"
    lines = ["\t".join(str(v) for v in row) for row in rows]
    (folder / name).write_text(head + "\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{name}: {len(rows)}")


# ---------- C, as far as the drivers need it ----------

def function(code, name):
    start = re.search(r"\b" + name + r"\([^;{]*\)\s*\{", code)
    if not start:
        raise SystemExit(f"{name} is gone from the source")
    return block(code, start.end() - 1)


def block(code, at):
    depth = 0
    for i in range(at, len(code)):
        depth += {"{": 1, "}": -1}.get(code[i], 0)
        if not depth:
            return code[at + 1:i]
    raise SystemExit("a block has no end")


def switches(body):
    """What runs for each product, one dictionary for each switch over the product."""
    out = []
    for m in re.finditer(r"switch\s*\((?:device->usb_pid|(?:device->)?usb_dev->descriptor\.idProduct)\)\s*\{", body):
        inner, depth, parts, last = block(body, m.end() - 1), 0, [], 0
        for t in re.finditer(r"[{}]|\bcase\s+(\w+)\s*:|\bdefault\s*:", inner):
            if t[0] in "{}":
                depth += 1 if t[0] == "{" else -1
            elif not depth:
                if parts:
                    parts[-1][1] = inner[last:t.start()]
                parts.append([t[1], ""])
                last = t.end()
        if parts:
            parts[-1][1] = inner[last:]
        runs = {}
        for i, (label, _) in enumerate(parts):
            ran = ""
            for _, text in parts[i:]:
                ran += text
                # Good enough: what is behind a condition is never this far to the left.
                if re.search(r"(^|\n) {8}(break|return\b[^;]*);", text):
                    break
            if label:
                runs[label] = ran
        out.append(runs)
    return out


def ids(header):
    return {n: int(v, 16) for n, v in re.findall(r"#define\s+(USB_DEVICE_ID_RAZER_\w+)\s+(0x[0-9A-Fa-f]+)", header)}


# ---------- Razer ----------

LEDS = {"ZERO_LED": 0, "SCROLL_WHEEL_LED": 1, "LOGO_LED": 4, "BACKLIGHT_LED": 5, "RIGHT_SIDE_LED": 16, "LEFT_SIDE_LED": 17}


def messages(text):
    """The messages built in there: name, arguments and transaction."""
    parts = re.split(r"request = (\w+)\((.*)\);", text)
    out = []
    for name, args, rest in zip(parts[1::3], parts[2::3], parts[3::3]):
        tid = re.search(r"transaction_id\.id = (0x\w+)", rest)
        out.append((name.removeprefix("razer_chroma_"), args, int(tid[1], 16) if tid else None))
    return out


def one(runs, label):
    """The message, if it is a single one that needs nothing before or after it."""
    all = messages(runs.get(label, ""))
    return all[0] if len(all) == 1 and all[0][2] is not None and "set_device_mode" not in runs[label] else None


def razer_light(at, label, blades):
    """How its light is set: (family, transaction, effects), (family, transaction) and the zones."""
    zones = {}
    for zone, led in (("", None), ("logo_", 4), ("scroll_", 1), ("backlight_", 5), ("left_", 17), ("right_", 16)):
        common = "_common" if zone else ""
        effects, found, leds = "", set(), set()
        for letter, name in (("S", "static"), ("C", "spectrum"), ("O", "none"), ("W", "wave"), ("B", "breath")):
            for runs in at(f"razer_attr_write_matrix_effect_{name}{common}")[:1]:
                m = one(runs, label)
                if name == "breath":  # The one for a single colour is the first of them.
                    single = [m for m in messages(runs.get(label, "")) if "breathing_single" in m[0] and m[2] is not None]
                    m = single[0] if single else None
                if not m or not re.fullmatch(r"(extended|standard)_matrix_effect_\w+", m[0]):
                    continue
                family = "e" if m[0][0] == "e" else "m"
                if "active_varstore" in m[1]:
                    family = "a"
                led_named = re.search(r"\b(\w+_LED)\b", m[1])
                leds.add(led if led is not None else LEDS.get(led_named[1]) if led_named else 5 if family == "m" else None)
                found.add((family, m[2]))
                effects += letter
        texts = [at(f"razer_attr_{w}_{'led' if zone else 'matrix'}_brightness")[0].get(label, "") for w in ("read", "write")]
        # Two messages in one place: the first is for laptops, the second for all others.
        read, write = (m[-1] if len(m) == 1 or "blade_brightness" in t else None for t in texts for m in [messages(t)[:2]] if m) \
            if all(messages(t) for t in texts) else (None, None)
        if len(found) != 1 or len(leds) != 1 or None in leds or not {"S", "O"} <= set(effects):
            continue
        # Its brightness has to come from a message that can be read back.
        bright = None
        if label in blades and all("blade_brightness" in t for t in texts):
            bright = ("b", 0xFF)
        elif read and write and read[2] == write[2] and label not in blades:
            kinds = {"extended_matrix_get_brightness": "e", "standard_get_led_brightness": "s"}
            kind = kinds.get(read[0])
            if kind and "active_varstore" in read[1]:
                kind = "a"
            named = re.search(r"\b(\w+_LED)\b", read[1])
            if kind and (zone or named and LEDS.get(named[1]) == next(iter(leds))):
                bright = (kind, read[2])
        if zone and not has_zone(at, zone, label):
            continue
        zones[leds.pop()] = (*found.pop(), effects), bright
    # The same for all zones, or only for those that agree with the first.
    if not zones:
        return None
    first = zones[max(zones, key=lambda z: (z == 4, z == 1, -z))]
    return *first, [z for z in zones if zones[z] == first]


ZONES = {}


def has_zone(at, zone, label):
    """The daemon tells which zones a model has. The driver takes any for some models."""
    return zone[:-1] in ZONES.get(label, ())


def razer(root, out):
    folder, rows, left = root / "openrazer", {}, collections.Counter()
    known = {}
    for name in ("mouse", "keyboards", "accessory"):
        text, classes = (folder / f"daemon/openrazer_daemon/hardware/{name}.py").read_text(encoding="utf-8"), {}
        for m in re.finditer(r"^class (\w+)\((\w+)\):\n(.*?)(?=^class |\Z)", text, re.S | re.M):
            me, body = dict(classes.get(m[2], {})), m[3]
            if t := re.search(r"USB_PID = (0x\w+)", body):
                me["pid"] = int(t[1], 16)
            if t := re.search(r"METHODS = (\w+\.METHODS \+ )?\[(.*?)\]", body, re.S):
                me["can"] = set(re.findall(r"'(\w+)'", t[2])) | (me.get("can", set()) if t[1] else set())
            if t := re.search(r"DPI_MAX = (\d+)", body):
                me["dpi"] = int(t[1])
            if t := re.search(r"POLL_RATES = \[([\d, ]+)\]", body):
                me["rates"] = [int(v) for v in t[1].split(",")]
            classes[m[1]] = me
            if "USB_PID" in body:
                known[me["pid"]] = me

    for driver, kind in (("razermouse", "mouse"), ("razerkbd", "keyboard"), ("razeraccessory", "light")):
        code = (folder / f"driver/{driver}_driver.c").read_text(encoding="utf-8")
        code = re.sub(r"//[^\n]*|/\*.*?\*/", "", code, flags=re.S)
        pids = ids((folder / f"driver/{driver}_driver.h").read_text(encoding="utf-8"))
        cache = {}

        def at(name):
            if name not in cache:
                cache[name] = switches(function(code, name)) if re.search(r"\b" + name + r"\([^;{]*\)\s*\{", code) else []
                cache[name] = cache[name] or [{}]
            return cache[name]

        blades = set(re.findall(r"USB_\w+", function(code, "is_blade_laptop"))) if kind == "keyboard" else set()
        for label, pid in sorted(pids.items(), key=lambda p: p[1]):
            d = known.get(pid, {})
            name = re.search(r'"Razer ([^"\\]+)', at("razer_attr_read_device_type")[0].get(label, ""))
            if not name:
                left["no name"] += 1
                continue
            can = d.get("can", set())
            ZONES[label] = {z for z in ("logo", "scroll", "backlight", "left", "right") if f"set_{z}_static" in can}
            speed = poll = battery = None
            rates = sorted(d.get("rates", [125, 500, 1000]))
            if kind == "mouse":
                read, write = one(at("razer_attr_read_dpi")[0], label), at("razer_attr_write_dpi")
                write = re.search(r"transaction_id\.id = (0x\w+)", write[1].get(label, "")) if len(write) > 1 else None
                if read and read[0] == "misc_get_dpi_xy" and write and int(write[1], 16) == read[2] and "get_dpi_xy" in can and d.get("dpi"):
                    speed = d["dpi"], read[2]
                read, write = messages(at("razer_attr_read_poll_rate")[0].get(label, "")), at("razer_attr_write_poll_rate")
                sets = messages(write[0].get(label, ""))
                number = {"misc_get_polling_rate": 1, "misc_get_polling_rate2": 2}.get(read[0][0] if len(read) == 1 else "")
                if number and len(sets) == 1 and sets[0][0] == read[0][0].replace("_get_", "_set_") and sets[0][2] == read[0][2]:
                    again = messages(write[1].get(label, "")) if len(write) > 1 else []
                    if number == 2 or set(rates) <= {125, 500, 1000}:
                        poll = number, read[0][2], again[0][2] if again else 0
            if kind != "light":
                level, status = (at(f"razer_attr_read_charge_{w}")[0].get(label, "") for w in ("level", "status"))
                tids = {t for t in re.findall(r"transaction_id\.id = (0x\w+)", level + status)}
                if level and status and len(tids) == 1:
                    battery = int(tids.pop(), 16)
            light = razer_light(at, label, blades)
            if not speed and not light:
                left["other messages"] += 1
                continue
            if pid in rows:
                raise SystemExit(f"{pid:04x} is there twice")
            effect, bright, leds = light or (None, None, [])
            rows[pid] = (
                f"{pid:04x}", kind[0], name[1].strip(),
                f"{speed[0]}:{speed[1]:02x}" if speed else "-",
                f"{poll[0]}:{poll[1]:02x}:{poll[2]:02x}:{','.join(map(str, rates))}" if poll else "-",
                f"{effect[0]}:{effect[1]:02x}:{effect[2]}:{','.join(map(str, sorted(leds, key=lambda z: (z != 4, z))))}" if effect else "-",
                f"{bright[0]}:{bright[1]:02x}" if bright else "-",
                f"{battery:02x}" if battery else "-",
            )
    print("razer left out:", dict(left), collections.Counter(r[1] for r in rows.values()), "with light:", sum(r[5] != "-" for r in rows.values()))
    save(out, "razer.tsv", "openrazer", [
        "product", "kind", "name", "highest-dpi:transaction", "polling-message:transaction:second-transaction:rates",
        "light-messages:transaction:effects:zones", "brightness-messages:transaction", "battery-transaction",
    ], [rows[p] for p in sorted(rows)])


# ---------- keyboards with VIA ----------

def effects(options, counted=False):
    """Names and values, as `name` or `value=name` where it is not simply the next one."""
    out, seen = [], set()
    for i, o in enumerate(options):
        name, value = o if isinstance(o, list) else (o, i)
        value = i if counted else value
        name = re.sub(r"^\d+\.\s*", "", str(name)).replace("_", " ").strip()
        name = name if name.startswith("RGB") else name.capitalize()
        if value < 2 and re.search("off|none|^(solid|on|all on|static)", name, re.I):
            name = ("Off", "Static")[value]
        while name in seen:
            name += " 2"
        seen.add(name)
        out.append(name if value == i else f"{value}={name}")
    return "|".join(out)


def controls(menu):
    """Every control in a menu, however deep."""
    if isinstance(menu, dict) and isinstance(menu.get("content"), list):
        if "type" in menu:
            yield menu
        else:
            for m in menu["content"]:
                yield from controls(m)


def keys(rows):
    """Where the keys are, in eighths. Turned ones only move, and of several choices the first is taken."""
    out, x0, x, y, angle, turn = [], 0, 0, 0, 0, (0, 0)
    for row in rows:
        if isinstance(row, dict):
            continue
        w = h = 1
        for k in row:
            if isinstance(k, dict):
                angle = k.get("r", angle)
                if "rx" in k or "ry" in k:
                    turn = k.get("rx", turn[0]), k.get("ry", turn[1])
                    x0, (x, y) = turn[0], turn
                x, y, w, h = x + k.get("x", 0), y + k.get("y", 0), k.get("w", w), k.get("h", h)
                continue
            legends = k.split("\n")
            choice = legends[3] if len(legends) > 3 else ""
            if re.fullmatch(r"\d+,\d+", legends[0]) and (not choice or choice.endswith(",0")):
                a, dx, dy = math.radians(angle), x + w / 2 - turn[0], y + h / 2 - turn[1]
                cx = turn[0] + dx * math.cos(a) - dy * math.sin(a)
                cy = turn[1] + dx * math.sin(a) + dy * math.cos(a)
                out.append([cx - w / 2, cy - h / 2, w, h, *map(int, legends[0].split(","))])
            x, w, h = x + w, 1, 1
        x, y = x0, y + 1
    left, top = (min((k[i] for k in out), default=0) for i in (0, 1))
    return [(*(round(v * 8) for v in (k[0] - left, k[1] - top, k[2], k[3])), k[4], k[5]) for k in out]


def via(root, out):
    names = lambda text, start: re.findall(r"^\s+'([^']+)',$", text[text.index(start):].partition("]")[0], re.M)
    menus = root / "via-reader/src/common-menus"
    usual = [
        effects(names((menus / "qmk_rgb_matrix.ts").read_text(encoding="utf-8"), "options: [\n")),
        effects(names((root / "via-app/src/utils/rgb-matrix-menu.ts").read_text(encoding="utf-8"), "rgbMatrixEffects = [")),
        effects(names((menus / "qmk_rgblight.ts").read_text(encoding="utf-8"), "options: [\n")),
    ]
    assert [len(u.split("|")) for u in usual] == [45, 51, 43], [len(u.split("|")) for u in usual]
    lists, boards, unsure = {u: i for i, u in enumerate(usual)}, {}, 0
    known = lambda options, counted=False: lists.setdefault(effects(options, counted), len(lists)) if options else "-"
    for version in ("src", "v3"):
        for f in sorted((root / "via" / version).rglob("*.json")):
            d = json.loads(f.read_text(encoding="utf-8"))
            id = "%04x%04x" % tuple(int(d[k], 16) for k in ("vendorId", "productId"))  # some leave out 0x
            size, all = d["matrix"], keys(d["layouts"]["keymap"])
            if any(k[4] >= size["rows"] or k[5] >= size["cols"] for k in all) or len({k[4:] for k in all}) != len(all):
                unsure += 1
                all = []
            b = boards.setdefault(id, {"matrix": "-", "under": "-", "old": "-"})
            if version == "src":
                light = d.get("lighting")
                b["old"] = known(light.get("underglowEffects"), True) if isinstance(light, dict) else "-"
            else:
                for c in (c for m in d.get("menus") or [] for c in controls(m)):
                    if c["type"] == "dropdown" and c["content"][1:] in ([3, 2], [2, 2]):
                        b["matrix" if c["content"][1] == 3 else "under"] = known(c["options"])
            shape = f"{size['rows']},{size['cols']}", ";".join(",".join(map(str, k)) for k in all)
            # Two for one device in the same version: nobody can tell which is right.
            if b.get("version") == version and b["shape"] != shape:
                unsure, shape = unsure + 1, (shape[0], "")
            b |= {"name": " ".join(str(d["name"]).split()), "version": version, "shape": shape}
    lines = [f"@{names}" for names in lists]
    lines += ["\t".join(map(str, (id, b["name"], b["matrix"], b["under"], b["old"], *b["shape"]))) for id, b in sorted(boards.items())]
    raw = "\n".join(lines).encode()
    (out / "via.z").write_bytes(zlib.compress(raw, 9))
    print(f"via.z: {len(boards)} keyboards, {len(lists)} lists of effects, {unsure} without a picture, {len(raw)} bytes packed to {(out / 'via.z').stat().st_size}")


# ---------- keyboards of ROYUAN ----------

# How the brands write themselves. Of others only the name of the keyboard is shown.
BRANDS = {
    "akko": "Akko", "attackshark": "Attack Shark", "hator": "Hator", "monsgeek": "MonsGeek", "yunzii": "YUNZII", "epomaker": "Epomaker", "keydous": "Keydous",
    "腹灵": "FL ESPORTS", "凯酷": "Keycool", "eweadnv": "EWEADN", "ajazzmouse": "AJAZZ", "ajazz": "AJAZZ", "gamakay2": "GamaKay", "gamakay": "GamaKay", "ousaid": "Ousaid",
    "royalaxe": "Royalaxe", "ikbc": "iKBC", "kiiboom": "KiiBOOM", "noppoo": "NOPPOO", "magegee": "MageGee", "abko": "ABKO", "vgn": "VGN", "vgnneon": "VGN", "meetion": "MeeTion",
    "womier": "Womier", "skyloong": "Skyloong", "cherry": "CHERRY", "micropack": "Micropack", "evofox": "EvoFox", "feker": "FEKER", "darmoshark": "Darmoshark", "freewolf": "Freewolf",
    "ardorgaming": "ARDOR GAMING", "msi": "MSI", "coolkiller": "CoolKiller", "jedel": "JEDEL", "fantech": "Fantech", "machenike": "Machenike", "luminkey": "Luminkey", "typhoon": "Typhoon",
    "mechlands": "MechLands", "delux": "Delux", "qwertykeys": "Qwertykeys", "firstblood": "FirstBlood", "kwumsy": "Kwumsy", "kreo": "Kreo", "colorful": "Colorful", "adx": "ADX", "tecknet": "TECKNET",
    "redthunder_k75_ultra": "RedThunder", "acirakb": "Acira", "xiberia": "XIBERIA",
}


def royuan(root, out):
    data, places = root / "sharkfin/app/src-tauri/data", root / "sharkfin/app/src/lib/layouts/vendor"
    read = lambda f: json.loads(f.read_text(encoding="utf-8"))
    devices, by_id, by_layout, lights = (read(data / f"{n}.json") for n in ("devices", "keymap-evidence", "matrix-evidence", "light-layouts"))
    told, claimed = read(data / "led-flags.json"), read(data / "led-flags.vendor.json")
    tables, rows, seen = {"*": {}, "#": {}, "=": {}}, [], set()

    def shared(kind, text):
        return tables[kind].setdefault(text, len(tables[kind])) if text else "-"

    def light(name):
        table = lights.get(name)
        if not table:
            return ""
        # r: takes a colour. Then the first way it can move that the board has.
        first = lambda e: next((str(i) for i, o in enumerate(e.get("options") or []) if o), "0")
        return "|".join([str(table["brightnessMax"]), *(f"{e['mode']}{'r' if e.get('rgb') and table['rgb'] else 'n'}{first(e)}" for e in table["effects"])])

    def layout(name):
        # The one of the author's own keyboard is kept apart. "Unknown" is no picture of any.
        f = places.parent / "x86.json" if name == "Common80_k72x86" else places / f"{name}.json"
        if name == "Unknown" or not f.exists():
            return ""
        keys = [k for k in read(f)["keys"] if k["matrixEntry"]]
        row = sorted(k["x"] for k in keys if k["code"] in ("KeyQ", "KeyW"))
        wide = row[1] - row[0] if len(row) == 2 else 46
        left, top = min(k["x"] for k in keys), min(k["y"] for k in keys)
        n = lambda v: round(v * 8 / wide)
        return ";".join(",".join(map(str, (
            n(k["x"] - left), n(k["y"] - top), max(n(k["w"] + 6), 4), max(n(k["h"] + 6), 4), bytes(k["matrixEntry"]).hex(), "-" if k["matrixIndex"] is None else k["matrixIndex"],
        ))) for k in sorted(keys, key=lambda k: (k["y"], k["x"])))

    for d in sorted(devices, key=lambda d: d["id"]):
        if d["id"] in seen:
            raise SystemExit(f"{d['id']} is there twice")
        seen.add(d["id"])
        can, id, family = d["features"], str(d["id"]), {"yc500": "y", "gen2": "g"}.get(d["family"], "-")
        flag = {"rainbow": 7} if d.get("ledFlagsSwapped") else told.get(id) or claimed.get(id)
        inner = d["internalName"]
        flags = "".join(letter for letter, does in (
            ("s", flag and flag["rainbow"] == 7), ("c", flag), ("b", d.get("bulkKeymap")), ("d", can["debounce"]), ("n", can["sleep24"] or can["sleepBT"]), ("e", can["sideLight"]), ("m", d["magnetic"]),
            # Only where its firmware was read, or someone tried it.
            ("w", d["magnetic"] and (d.get("hallRoundTrip") or inner.startswith({"g": "ry5088_", "y": "yc3121_"}.get(family, "?")))),
        ) if does)
        matrix = (by_id.get(id) or by_layout.get(d["keyLayout"]) or {}).get("matrix", [])
        brand, name = BRANDS.get(d["company"].lower(), ""), " ".join((d["displayName"] or d["name"]).split())
        rows.append((
            id, name if name.lower().startswith(brand.lower()) else f"{brand} {name}", family, flags, shared("*", light(d["lightLayout"])), shared("#", layout(d["keyLayout"])),
            shared("=", bytes(matrix).hex().rstrip("0")), d["profiles"], d.get("ledColourScale", 255),
        ))
    makers = sorted({d["vendorId"] for d in devices})
    lines = ["@" + ",".join(f"{v:04x}" for v in makers)] + [f"{kind}{text}" for kind, all in tables.items() for text in all] + ["\t".join(map(str, r)) for r in rows]
    raw = "\n".join(lines).encode()
    (out / "royuan.z").write_bytes(zlib.compress(raw, 9))
    print(f"royuan.z: {len(rows)} keyboards, {[len(t) for t in tables.values()]} lights, layouts and wirings, {len(raw)} bytes packed to {(out / 'royuan.z').stat().st_size}")


if __name__ == "__main__":
    root, out = map(pathlib.Path, sys.argv[1:3])
    out.mkdir(parents=True, exist_ok=True)
    root.mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor() as pool:
        list(pool.map(lambda name: fetch(root, name), SOURCES))
    razer(root, out)
    via(root, out)
    royuan(root, out)
