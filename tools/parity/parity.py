#!/usr/bin/env python3
"""T5 visual parity: screenshot an app on the parity emulator.

    parity.py capture --app upstream --apk APK --serial emulator-5590 \
        --screens tools/parity/screens.json --fixtures fixtures/parity --out DIR

Prepares the device (clock, time zone, locale, font scale, density,
animations, demo-mode status bar), installs the APK, loads the dataset, then
walks screens.json: for every screen it applies the screen's state, opens it,
waits until two consecutive frames are identical and saves PNGs plus
DIR/manifest.json. Everything app-specific lives in an adapter class
(Upstream here; M3 adds Ours) so both apps are driven through the same
screen ids, states and capture modes.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from datetime import date, datetime, timezone
from pathlib import Path

from PIL import Image, ImageChops

import report  # the sibling script: verdicts and tolerances


def log(msg: str) -> None:
    print(msg, flush=True)


class AdbError(RuntimeError):
    pass


@dataclass(frozen=True)
class Rect:
    left: int
    top: int
    right: int
    bottom: int

    @staticmethod
    def parse(bounds: str) -> "Rect":
        m = re.fullmatch(r"\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]", bounds)
        if not m:
            raise ValueError(f"bad bounds {bounds!r}")
        return Rect(*map(int, m.groups()))

    @property
    def height(self) -> int:
        return self.bottom - self.top

    def box(self) -> tuple[int, int, int, int]:
        return (self.left, self.top, self.right, self.bottom)


class Device:
    """adb against one serial. Never touches other emulators."""

    def __init__(self, serial: str):
        self.serial = serial
        self.density = 420

    def run(self, *args: str, data: bytes | None = None, check: bool = True,
            timeout: float = 180) -> bytes:
        cmd = ["adb", "-s", self.serial, *args]
        p = subprocess.run(cmd, input=data, capture_output=True, timeout=timeout)
        if check and p.returncode != 0:
            raise AdbError(f"{' '.join(cmd)} → {p.returncode}: "
                           f"{(p.stdout + p.stderr).decode(errors='replace').strip()}")
        return p.stdout

    def sh(self, cmd: str, check: bool = True) -> str:
        return self.run("shell", cmd, check=check).decode(errors="replace").strip()

    def root(self, attempts: int = 10) -> None:
        """`adb root`, retried: right after boot adbd sometimes drops the
        request ("unable to connect for root: closed")."""
        for _ in range(attempts):
            self.run("root", check=False, timeout=60)
            time.sleep(2)
            self.run("wait-for-device", check=False, timeout=60)
            if self.sh("id -u", check=False) == "0":
                return
        raise AdbError("adb root failed (google_apis images allow it; is this a playstore image?)")

    def wait_boot(self, timeout: float = 300) -> None:
        self.run("wait-for-device", timeout=timeout)
        deadline = time.time() + timeout
        while self.sh("getprop sys.boot_completed", check=False) != "1":
            if time.time() > deadline:
                raise AdbError("device did not finish booting")
            time.sleep(1)

    # -- frames ---------------------------------------------------------

    def frame(self) -> bytes:
        """Raw RGBA pixels of the current frame (screencap without -p)."""
        raw = self.run("exec-out", "screencap")
        w, h, fmt = struct.unpack_from("<III", raw)
        if fmt != 1:  # RGBA_8888
            raise AdbError(f"unexpected screencap pixel format {fmt}")
        pixels = raw[len(raw) - w * h * 4:]
        return struct.pack("<II", w, h) + pixels

    @staticmethod
    def image(frame: bytes) -> Image.Image:
        w, h = struct.unpack_from("<II", frame)
        return Image.frombuffer("RGBA", (w, h), frame[8:], "raw", "RGBA", 0, 1).convert("RGB")

    def settle(self, min_wait: float = 0.3, timeout: float = 12.0) -> tuple[bytes, bool]:
        """Waits until three consecutive frames (≥0.25 s apart) are identical.
        Returns the frame and whether it settled before the timeout."""
        time.sleep(min_wait)
        prev = self.frame()
        same = 0
        deadline = time.time() + timeout
        while time.time() < deadline:
            time.sleep(0.25)
            cur = self.frame()
            same = same + 1 if cur == prev else 0
            if same >= 2:
                return cur, True
            prev = cur
        return prev, False

    # -- UI tree --------------------------------------------------------

    def ui(self) -> ET.Element:
        last = b""
        for _ in range(5):
            out = self.run("exec-out", "uiautomator", "dump", "/dev/tty", check=False)
            start, end = out.find(b"<?xml"), out.rfind(b"</hierarchy>")
            if start >= 0 and end > start:
                return ET.fromstring(out[start:end + len(b"</hierarchy>")])
            last = out
            time.sleep(1)
        raise AdbError(f"uiautomator dump failed: {last[-300:]!r}")

    @staticmethod
    def find(root: ET.Element, resource_id: str) -> list[Rect]:
        return [Rect.parse(n.get("bounds", "")) for n in root.iter("node")
                if n.get("resource-id") == resource_id]

    # -- input ----------------------------------------------------------

    @property
    def wheel_px(self) -> int:
        """Content distance of one mouse-wheel notch: Android's vertical
        scroll factor, 64 dp (168 px at 420 dpi)."""
        return round(64 * self.density / 160)

    def wheel(self, x: int, y: int, notches: int) -> None:
        """Scrolls the view under (x, y) down by `notches` wheel steps.
        Touch drags are not used: whether a drag ends in a fling varies run
        to run (measured: 4 of 6 identical drags flung by 300-540 px), while
        wheel steps move the content by exactly notches × wheel_px."""
        self.sh(f"input mouse scroll {x} {y} --axis VSCROLL,{-notches}")

    def swipe_left(self, w: int, h: int) -> None:
        self.sh(f"input swipe {int(w * 0.85)} {h // 2} {int(w * 0.15)} {h // 2} 150")


def stitch(frames: list[bytes], density: int, viewport: Rect) -> Image.Image:
    """One full-length image from frames taken while scrolling down.

    `viewport` is the scrolling container's bounds; above it is the fixed
    header (status bar, toolbar), taken from the first frame because a
    toolbar may change shade once content scrolls under it. Between the
    toolbar's shadow and the bottom guard band (where the gesture-nav pill
    overlays the content) frames are aligned by voting on rows that occur
    once, then checked with a tolerance (see _shift). Each later frame
    contributes only its newly revealed rows, so the result depends on the
    content and the (deterministic) wheel offsets, not on the frame count.
    """
    imgs = [Device.image(f) for f in frames]
    if len(imgs) == 1:
        return imgs[0]
    w, h = imgs[0].size
    stride = w * 4
    rows = [[hash(f[8 + i * stride: 8 + (i + 1) * stride]) for i in range(h)] for f in frames]
    top = viewport.top
    end = min(viewport.bottom, h - round(48 * density / 160))  # gesture-nav inset
    band = top + round(8 * density / 160)  # below the toolbar's shadow
    pieces = [imgs[0].crop((0, 0, w, end))]
    for a, b, ia, ib in zip(rows, rows[1:], imgs, imgs[1:]):
        s = _shift(a[band:end], b[band:end], ia.crop((0, band, w, end)), ib.crop((0, band, w, end)))
        if s is None:
            dump = Path(os.environ.get("TMPDIR", "/tmp"))
            ia.save(dump / "parity-stitch-a.png")
            ib.save(dump / "parity-stitch-b.png")
            raise AdbError(f"stitch: consecutive frames don't overlap "
                           f"(header {top} rows; frames saved as {dump}/parity-stitch-[ab].png)")
        if s:
            pieces.append(ib.crop((0, end - s, w, end)))
    pieces.append(imgs[-1].crop((0, end, w, h)))
    out = Image.new("RGB", (w, sum(p.size[1] for p in pieces)))
    y = 0
    for p in pieces:
        out.paste(p, (0, y))
        y += p.size[1]
    return out


def _shift(a: list[int], b: list[int], ia: Image.Image, ib: Image.Image) -> int | None:
    """The s for which b is a scrolled up by s rows. Candidates come from
    rows that occur exactly once in a; the first whose overlap has visible
    differences (channel delta > 16) in at most 1% of its rows (and ≥ 4)
    wins. Hairlines such as card borders land on fractional positions and
    render a shade lighter or darker depending on the scroll offset."""
    where: dict[int, list[int]] = {}
    for i, r in enumerate(a):
        where.setdefault(r, []).append(i)
    votes: dict[int, int] = {}
    for j, r in enumerate(b):
        if len(where.get(r, ())) == 1:
            s = where[r][0] - j
            if 0 < s < len(a):
                votes[s] = votes.get(s, 0) + 1
    w, n = ia.size
    for s in sorted(votes, key=lambda s: (-votes[s], s))[:5]:
        ra, gb, ba = ImageChops.difference(ia.crop((0, s, w, n)), ib.crop((0, 0, w, n - s))).split()
        mask = ImageChops.lighter(ImageChops.lighter(ra, gb), ba).point(lambda v: 255 if v > 16 else 0)
        bad_rows = sum(mask.resize((1, n - s), Image.Resampling.BOX).histogram()[1:])
        if bad_rows <= max(4, (n - s) // 100):
            return s
    return None


# -- device preparation -------------------------------------------------

# Status bar: clock and battery only. Demo mode alone isn't enough: real
# connectivity icons (a second wifi icon, a satellite icon) that arrive a
# few seconds after boot still show up on some boots, so every other slot
# is hidden with SystemUI's icon_blacklist as well.
HIDDEN_ICONS = ("wifi,mobile,airplane,satellite,ethernet,vpn,bluetooth,location,alarm_clock,"
                "volume,zen,mute,speakerphone,cast,hotspot,headset,data_saver,managed_profile,"
                "sensors_off,rotate,nfc,call_strength,connected_display,tty,ime,sync_active")
DEMO = [
    "enter",
    "clock -e hhmm 1200",
    "battery -e level 100 -e plugged false -e powersave false",
    "network -e wifi hide -e mobile hide -e airplane hide -e satellite hide",
    "notifications -e visible false",
    "status -e volume hide -e bluetooth hide -e location hide -e alarm hide "
    "-e sync hide -e tty hide -e eri hide -e mute hide -e speakerphone hide",
]


def epoch_ms(dataset: dict) -> int:
    d = date.fromisoformat(dataset["today"])
    hh, mm, ss = map(int, dataset["time"].split(":"))
    # The dataset's zone is UTC (asserted in prepare).
    return int(datetime(d.year, d.month, d.day, hh, mm, ss, tzinfo=timezone.utc).timestamp() * 1000)


def prepare(dev: Device, dataset: dict, spec: dict) -> dict:
    """Puts the device into the state screens.json's `device` block
    describes. Returns what was observed, for the manifest."""
    want = spec["device"]
    if dataset["timezone"] != "UTC" or want["timezone"] != "UTC":
        raise SystemExit("parity: only a UTC dataset is supported (epoch maths)")
    dev.root()
    dev.wait_boot()
    s = dev.sh
    # Locale: change only if needed (needs a framework restart).
    locale = s("getprop persist.sys.locale") or s("getprop ro.product.locale")
    if locale != want["locale"]:
        log(f"::: locale {locale!r} → {want['locale']} (restarting the framework)")
        s(f"setprop persist.sys.locale {want['locale']}; stop; start")
        time.sleep(5)
        dev.wait_boot()
    # Clock: fixed date and time, no network time.
    s("settings put global auto_time 0; settings put global auto_time_zone 0")
    s(f"cmd alarm set-timezone {want['timezone']}")
    s(f"cmd alarm set-time {epoch_ms(dataset)}")
    # Display: the AVD's native size and density, default font scale.
    s("wm size reset; wm density reset")
    s(f"settings put system font_scale {want['font_scale']}")
    size, dens = s("wm size"), s("wm density")
    if want["screen"] not in size or str(want["density_dpi"]) not in dens:
        s(f"wm size {want['screen']}; wm density {want['density_dpi']}")
    dev.density = want["density_dpi"]
    s("cmd uimode night no")
    for k in ("window_animation_scale", "transition_animation_scale", "animator_duration_scale"):
        s(f"settings put global {k} 0")
    # Nothing that could pop up over the app.
    s("settings put global heads_up_notifications_enabled 0")
    s("settings put secure spell_checker_enabled 0")
    s("settings put secure show_ime_with_hard_keyboard 0")
    s("svc power stayon true; settings put system screen_off_timeout 1800000")
    s("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
    s("am broadcast -a android.intent.action.CLOSE_SYSTEM_DIALOGS", check=False)
    # Status bar: SystemUI demo mode. Airplane mode first, so no real
    # mobile/satellite/wifi state can reach the status bar later.
    s("cmd connectivity airplane-mode enable")
    s(f"settings put secure icon_blacklist {HIDDEN_ICONS}")
    s("settings put global sysui_demo_allowed 1")
    for cmd in DEMO:
        verb, _, extra = cmd.partition(" ")
        s(f"am broadcast -a com.android.systemui.demo -e command {verb} {extra}".strip())
    # Notifications posted since boot still show their status-bar icon in
    # demo mode, e.g. Safety Center's "no screen lock" shield, which appears
    # some time after the AVD boots (gotcha 10): snooze them all for a day.
    for key in s("cmd notification list", check=False).splitlines():
        if key.strip() and "'" not in key:
            s(f"cmd notification snooze --for 86400000 '{key.strip()}'", check=False)
    observed = {
        "date": s("date '+%Y-%m-%d %H:%M:%S %Z'"),
        "locale": s("getprop persist.sys.locale") or s("getprop ro.product.locale"),
        "wm_size": s("wm size").replace("\n", "; "),
        "wm_density": s("wm density").replace("\n", "; "),
        "font_scale": s("settings get system font_scale"),
        "night_mode": s("cmd uimode night"),
        "sdk": s("getprop ro.build.version.sdk"),
        "fingerprint": s("getprop ro.build.fingerprint"),
    }
    if not observed["date"].startswith(dataset["today"]):
        raise SystemExit(f"parity: device date is {observed['date']}, want {dataset['today']}")
    return observed


# -- app adapters ---------------------------------------------------------


class Upstream:
    """org.isoron.uhabits debug build. State goes into its SharedPreferences
    file; screens open with `am start` (adbd is root, so non-exported
    activities open too)."""

    name = "upstream"
    package = "org.isoron.uhabits"
    THEMES = {"auto": 0, "dark": 1, "light": 2}

    def __init__(self, dev: Device, dataset: dict, spec: dict):
        self.dev, self.dataset, self.spec = dev, dataset, spec
        self.ids = {h["slug"]: h["id"] for h in dataset["habits"]}

    def element(self, name: str) -> str:
        return f"{self.package}:id/{self.spec['elements'][name]['upstream']}"

    def install(self, apk: Path) -> None:
        self.dev.run("uninstall", self.package, check=False)
        self.dev.run("install", "-r", "-t", str(apk), timeout=300)
        self.dev.sh(f"pm grant {self.package} android.permission.POST_NOTIFICATIONS", check=False)
        self.dev.sh(f"appops set {self.package} SCHEDULE_EXACT_ALARM allow", check=False)

    def _write(self, rel: str, data: bytes) -> None:
        """Writes a file inside the app's data dir through run-as, then reads
        it back: exec-in can return before the remote `cat` has finished."""
        p = self.package
        self.dev.sh(f"run-as {p} mkdir -p {Path(rel).parent}")
        want = hashlib.sha256(data).hexdigest()
        for _ in range(3):
            self.dev.run("exec-in", "run-as", p, "sh", "-c", f"cat > {rel}", data=data)
            for _ in range(20):
                got = self.dev.sh(f"run-as {p} sha256sum {rel}", check=False).split(" ")[0]
                if got == want:
                    return
                time.sleep(0.25)
        raise AdbError(f"could not write {rel} into {p}")

    def load_dataset(self, db: Path) -> None:
        self.dev.sh(f"am force-stop {self.package}")
        self._write("databases/uhabits.db", db.read_bytes())
        self.dev.sh(f"run-as {self.package} rm -f databases/uhabits.db-journal "
                    "databases/uhabits.db-wal databases/uhabits.db-shm")

    def apply_state(self, state: dict) -> None:
        today = date.fromisoformat(self.dataset["today"])
        day_ms = int(datetime(today.year, today.month, today.day,
                              tzinfo=timezone.utc).timestamp() * 1000)
        hint_number, hint_ms = {
            "none": (100, day_ms),            # every hint already shown today
            "first": (-1, day_ms - 86_400_000),  # hint 0 is due
        }[state["hint"]]
        b = lambda k, v: f'    <boolean name="{k}" value="{str(bool(v)).lower()}" />'  # noqa: E731
        lines = [
            b("pref_first_run", not state["first_run_done"]),
            f'    <int name="last_hint_number" value="{hint_number}" />',
            f'    <long name="last_hint_timestamp" value="{hint_ms}" />',
            f'    <int name="pref_theme" value="{self.THEMES[state["theme"]]}" />',
            b("pref_pure_black", state["pure_black"]),
            f'    <string name="pref_default_order">{state["order"]}</string>',
            f'    <string name="pref_default_secondary_order">{state["secondary_order"]}</string>',
            b("pref_show_completed", state["show_completed"]),
            b("pref_show_archived", state["show_archived"]),
            b("pref_unknown_enabled", state["question_marks"]),
            b("pref_checkmark_reverse_order", state["reverse_days"]),
        ]
        xml = "<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n<map>\n"
        xml += "\n".join(lines) + "\n</map>\n"
        # Killed first, so the process can't write its cached copy back.
        self.dev.sh(f"am force-stop {self.package}")
        self._write(f"shared_prefs/{self.package}_preferences.xml", xml.encode())

    def launch(self, screen: dict) -> None:
        p, kind = self.package, screen["screen"]
        act = {
            "list": ".MainActivity",
            "detail": ".activities.habits.show.ShowHabitActivity",
            "edit": ".activities.habits.edit.EditHabitActivity",
            "edit_new": ".activities.habits.edit.EditHabitActivity",
            "settings": ".activities.settings.SettingsActivity",
            "about": ".activities.about.AboutActivity",
            "intro": ".activities.intro.IntroActivity",
        }[kind]
        args = ""
        if kind == "detail":
            args = f"-d content://{p}/habit/{self.ids[screen['habit']]}"
        elif kind == "edit":
            args = f"--el habitId {self.ids[screen['habit']]}"
        elif kind == "edit_new":
            args = f"--ei habitType {dict(yes_no=0, numerical=1)[screen['habit_type']]}"
        out = self.dev.sh(f"am start -W -n {p}/{act} {args}")
        if "Status: ok" not in out:
            raise AdbError(f"am start {act} failed: {out}")


class Ours:
    """com.idanreed.tandem debug build (shells/android, docs/android.md).

    The app keeps its data and preferences in the Rust core's store, so
    everything goes through a debug-only hook, `.debug.ParityReceiver`
    (not exported; adbd is root). The app id is Tandem's, its classes keep the
    `com.idanreed.habits` package, so components are named in full:

    - load_dataset: the .db is copied into the app with run-as, then
      imported through the app's own Loop .db import (`ImportEvent::FilePicked`,
      as the file picker does). The first launch's intro is ended by the
      `first_run_done` state below.
    - apply_state: the app is force-stopped, then the hook writes every state
      key into the store's `prefs` table (upstream's key names) and starts a
      fresh core on them.
    - launch: navigation is the core's, so the hook sends the events a user
      would (open a habit, select and edit it, create one, open settings or
      about), then MainActivity is started and draws that route. The intro is
      what a first run shows, so it is reached by setting `pref_first_run`.

    Elements are Compose test tags exposed as resource ids
    (testTagsAsResourceId), so element() is the bare tag.
    """

    name = "ours"
    package = "com.idanreed.tandem"
    receiver = "com.idanreed.tandem/com.idanreed.habits.debug.ParityReceiver"
    THEMES = Upstream.THEMES

    def __init__(self, dev: Device, dataset: dict, spec: dict):
        self.dev, self.dataset, self.spec = dev, dataset, spec
        self.uuids = {h["slug"]: h["uuid"] for h in dataset["habits"]}
        self.files = f"/data/user/0/{self.package}/files"

    def element(self, name: str) -> str:
        return self.spec["elements"][name]["ours"]

    def install(self, apk: Path) -> None:
        self.dev.run("uninstall", self.package, check=False)
        self.dev.run("install", "-r", "-t", str(apk), timeout=300)
        self.dev.sh(f"pm grant {self.package} android.permission.POST_NOTIFICATIONS", check=False)

    def _write(self, rel: str, data: bytes) -> None:
        """As Upstream._write: run-as, then the sha256 read back."""
        p = self.package
        self.dev.sh(f"run-as {p} mkdir -p {Path(rel).parent}")
        want = hashlib.sha256(data).hexdigest()
        for _ in range(3):
            self.dev.run("exec-in", "run-as", p, "sh", "-c", f"cat > {rel}", data=data)
            for _ in range(20):
                got = self.dev.sh(f"run-as {p} sha256sum {rel}", check=False).split(" ")[0]
                if got == want:
                    return
                time.sleep(0.25)
        raise AdbError(f"could not write {rel} into {p}")

    def _hook(self, action: str, extras: str) -> str:
        """One broadcast to the hook; `am broadcast` waits for its answer."""
        out = self.dev.sh(f"am broadcast --include-stopped-packages -n {self.receiver} "
                          f"-a com.idanreed.habits.debug.{action} {extras}")
        m = re.search(r'result=(-?\d+), data="(.*)"', out)
        if not m or m.group(1) != "-1":
            raise AdbError(f"hook {action} failed: {out}")
        return m.group(2)

    def load_dataset(self, db: Path) -> None:
        self.dev.sh(f"am force-stop {self.package}")
        self._write("files/parity/parity.db", db.read_bytes())
        result = self._hook("IMPORT", f"--es path {self.files}/parity/parity.db")
        log(f"    import: {result}")
        if "imported" not in result.lower():
            raise AdbError(f"the import didn't succeed: {result}")

    def _prefs(self, prefs: dict[str, object]) -> None:
        spec = ";".join(f"{k}={str(v).lower() if isinstance(v, bool) else v}" for k, v in prefs.items())
        # Killed first, so a running core can't write its prefs back.
        self.dev.sh(f"am force-stop {self.package}")
        self._hook("PREFS", f"--es prefs '{spec}'")

    def apply_state(self, state: dict) -> None:
        today = date.fromisoformat(self.dataset["today"])
        day_ms = int(datetime(today.year, today.month, today.day,
                              tzinfo=timezone.utc).timestamp() * 1000)
        hint_number, hint_ms = {
            "none": (100, day_ms),               # every hint already shown today
            "first": (-1, day_ms - 86_400_000),  # hint 0 is due
        }[state["hint"]]
        self._prefs({
            "pref_first_run": not state["first_run_done"],
            "last_hint_number": hint_number,
            "last_hint_timestamp": hint_ms,
            "pref_theme": self.THEMES[state["theme"]],
            "pref_pure_black": state["pure_black"],
            "pref_default_order": state["order"],
            "pref_default_secondary_order": state["secondary_order"],
            "pref_show_completed": state["show_completed"],
            "pref_show_archived": state["show_archived"],
            "pref_unknown_enabled": state["question_marks"],
            "pref_checkmark_reverse_order": state["reverse_days"],
        })

    def launch(self, screen: dict) -> None:
        kind = screen["screen"]
        if kind == "intro":
            # A first run shows the intro (the core pushes it at startup).
            self._prefs({"pref_first_run": True})
        elif kind != "list":
            extras = f"--es route {kind}"
            if kind in ("detail", "edit"):
                extras += f" --es habit {self.uuids[screen['habit']]}"
            elif kind == "edit_new":
                extras += f" --ez numerical {str(screen['habit_type'] == 'numerical').lower()}"
            self._hook("OPEN", extras)
        out = self.dev.sh(f"am start -W -n {self.package}/com.idanreed.habits.MainActivity")
        if "Status: ok" not in out:
            raise AdbError(f"am start MainActivity failed: {out}")


ADAPTERS = {"upstream": Upstream, "ours": Ours}


# -- capture ---------------------------------------------------------------


class Capture:
    # After `am start -W`: views show their scrollbars for ~1.5 s after
    # attaching (4 × the 300 ms fade delay, plus the fade), long enough to
    # fool the stability check, so the first frame waits that out.
    LAUNCH_WAIT = 1.8
    # After a wheel step the scrollbar shows for 300 ms, then fades in 250.
    SCROLL_WAIT = 0.7

    def __init__(self, dev: Device, app, spec: dict, out: Path):
        self.dev, self.app, self.spec, self.out = dev, app, spec, out
        self.shots: list[dict] = []
        self.unsettled: list[str] = []

    def save(self, shot_id: str, screen: dict, kind: str, img: Image.Image, settled: bool,
             crop: Rect | None = None, note: str = "") -> None:
        if crop:
            img = img.crop(crop.box())
        name = f"{shot_id}.png"
        img.save(self.out / name, optimize=False, compress_level=6)
        if not settled:
            self.unsettled.append(shot_id)
        entry = {
            "id": shot_id,
            "file": name,
            "screen": screen["id"],
            "kind": kind,
            "size": list(img.size),
            "sha256": hashlib.sha256(img.tobytes()).hexdigest(),
            "settled": settled,
            "describe": screen["describe"],
            "state": screen["state"],
        }
        if crop:
            entry["crop"] = list(crop.box())
        if note:
            entry["note"] = note
        self.shots.append(entry)
        log(f"    {name} {img.size[0]}x{img.size[1]}{'' if settled else ' (UNSETTLED)'}{' ' + note if note else ''}")

    def absent(self, shot_id: str, screen: dict, why: str) -> None:
        self.shots.append({"id": shot_id, "screen": screen["id"], "kind": "card",
                           "absent": True, "note": why})
        log(f"    {shot_id}: absent ({why})")

    def size(self) -> tuple[int, int]:
        w, h = map(int, re.findall(r"(\d+)x(\d+)", self.dev.sh("wm size"))[-1])
        return w, h

    def screen_shot(self, screen: dict) -> None:
        frame, ok = self.dev.settle(min_wait=self.LAUNCH_WAIT)
        self.save(screen["id"], screen, "screen", self.dev.image(frame), ok)

    def scroll(self, screen: dict, max_steps: int = 20) -> None:
        """Scrolls the screen's largest scrollable view to the end in wheel
        steps and stitches one image."""
        w, h = self.size()
        frame, ok = self.dev.settle(min_wait=self.LAUNCH_WAIT)
        frames, all_ok = [frame], ok
        scrollables = [Rect.parse(n.get("bounds", "")) for n in self.dev.ui().iter("node")
                       if n.get("scrollable") == "true"]
        if scrollables:
            vp = max(scrollables, key=lambda r: (r.right - r.left) * r.height)
            notches = max(1, int(vp.height * 0.6) // self.dev.wheel_px)
            for _ in range(max_steps):
                self.dev.wheel(w // 2, (vp.top + vp.bottom) // 2, notches)
                nxt, ok = self.dev.settle(min_wait=self.SCROLL_WAIT)
                if nxt == frames[-1]:
                    break
                frames.append(nxt)
                all_ok &= ok
        if len(frames) == 1:
            self.save(screen["id"], screen, "full", self.dev.image(frame), all_ok)
            return
        self.save(screen["id"], screen, "full", stitch(frames, self.dev.density, vp), all_ok,
                  note=f"stitched from {len(frames)} frames")

    def slides(self, screen: dict) -> None:
        w, h = self.size()
        for n in range(1, screen.get("slides", 1) + 1):
            if n > 1:
                self.dev.swipe_left(w, h)
            frame, ok = self.dev.settle(min_wait=self.LAUNCH_WAIT if n == 1 else 0.8)
            self.save(f"{screen['id']}.s{n}", screen, "slide", self.dev.image(frame), ok)

    def cards(self, screen: dict) -> None:
        """Walks the scroll view down in wheel steps, cropping every card
        while it is fully visible, then stitches the frames into <id>.png.
        uiautomator clips bounds to the visible area, so a card counts as
        complete only when its bounds sit strictly inside the viewport."""
        w, h = self.size()
        px = self.dev.wheel_px
        frame, all_ok = self.dev.settle(min_wait=self.LAUNCH_WAIT)
        frames = [frame]
        ids = {name: self.app.element(name) for name in self.spec["cards"]}
        scroll_id = self.app.element("detail.scroll")
        done: set[str] = set()
        seen: set[str] = set()
        at_top, at_end = True, False
        for _ in range(40):
            ui = self.dev.ui()
            vps = self.dev.find(ui, scroll_id)
            if not vps:
                raise AdbError(f"{screen['id']}: no {scroll_id} on screen")
            vp = vps[0]
            visible = {}
            for name, rid in ids.items():
                found = self.dev.find(ui, rid)
                if found and found[0].height > 0:
                    visible[name] = found[0]
            seen.update(visible)
            img = self.dev.image(frames[-1])
            clipped = None
            for name in self.spec["cards"]:
                r = visible.get(name)
                if name in done or r is None:
                    continue
                # Bounds touching the viewport edge may be clipped, except at
                # the top before any scroll and at the bottom once the
                # content can't scroll further.
                top_ok = r.top > vp.top or (at_top and r.top == vp.top)
                bottom_ok = r.bottom < vp.bottom or (at_end and r.bottom == vp.bottom)
                if top_ok and bottom_ok:
                    self.save(f"{screen['id']}.{name}", screen, "card", img, all_ok, crop=r)
                    done.add(name)
                elif clipped is None:
                    clipped = (name, r)
            if at_end:
                break
            # Bring the first clipped card's top just under the viewport top
            # (whole wheel steps, never past it), or scroll most of a page.
            if clipped and clipped[1].top - vp.top >= px:
                notches = (clipped[1].top - vp.top) // px
            else:
                if clipped:
                    # Within one step of the top and still cut off: the card
                    # is taller than the viewport. Keep what is visible.
                    name, r = clipped
                    self.save(f"{screen['id']}.{name}", screen, "card", img, all_ok, crop=r,
                              note="taller than the viewport; top part only")
                    done.add(name)
                notches = int(vp.height * 0.6) // px
            self.dev.wheel(w // 2, (vp.top + vp.bottom) // 2, max(1, notches))
            at_top = False
            nxt, ok = self.dev.settle(min_wait=self.SCROLL_WAIT)
            if nxt == frames[-1]:
                at_end = True  # one more pass, to take what the end reveals
            else:
                frames.append(nxt)
                all_ok &= ok
        for name in self.spec["cards"]:
            if name not in done:
                why = "not shown by the app" if name not in seen else "never fully visible"
                self.absent(f"{screen['id']}.{name}", screen, why)
        self.save(screen["id"], screen, "full", stitch(frames, self.dev.density, vp), all_ok,
                  note=f"stitched from {len(frames)} frames")

    def run(self, screens: list[dict]) -> None:
        base = dict(self.spec["base_state"])
        base.pop("about", None)
        for screen in screens:
            t0 = time.time()
            log(f"::: {screen['id']}")
            state = {**base, **screen["state"]}
            self.app.apply_state(state)
            self.app.launch(screen)
            {
                "screen": self.screen_shot,
                "scroll": self.scroll,
                "cards": self.cards,
                "slides": self.slides,
            }[screen["capture"]](screen)
            log(f"    ({time.time() - t0:.1f}s)")


def capture(args: argparse.Namespace) -> None:
    spec = json.loads(Path(args.screens).read_text())
    fixtures = Path(args.fixtures)
    dataset = json.loads((fixtures / "dataset.json").read_text())
    screens = spec["screens"]
    if args.only:
        screens = [s for s in screens if re.search(args.only, s["id"])]
    out = Path(args.out)
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)

    t0 = time.time()
    dev = Device(args.serial)
    log(f"::: preparing {args.serial}")
    observed = prepare(dev, dataset, spec)
    app = ADAPTERS[args.app](dev, dataset, spec)
    if args.apk:
        log(f"::: installing {args.apk}")
        app.install(Path(args.apk))
    log(f"::: loading {fixtures / dataset['db']}")
    app.load_dataset(fixtures / dataset["db"])
    cap = Capture(dev, app, spec, out)
    cap.run(screens)

    apk_sha = hashlib.sha256(Path(args.apk).read_bytes()).hexdigest() if args.apk else None
    for shot in cap.shots:
        shot["apk_sha256"] = apk_sha
    manifest = {
        "app": app.name,
        "apk": args.apk,
        "apk_sha256": apk_sha,
        "source": args.source,
        "only": args.only,
        "dataset": {k: v for k, v in dataset.items() if k != "habits"},
        "device": {"serial": args.serial, **observed},
        "screens_version": spec["version"],
        "seconds": round(time.time() - t0, 1),
        "unsettled": cap.unsettled,
        "shots": cap.shots,
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    n = sum(1 for s in cap.shots if not s.get("absent"))
    log(f"::: {n} PNGs in {out} ({manifest['seconds']}s)")
    if cap.unsettled:
        log(f"::: WARNING: {len(cap.unsettled)} shots never settled: {', '.join(cap.unsettled)}")


def promote(args: argparse.Namespace) -> None:
    """Makes a successful run (STAGED, from `capture --out`) the current set
    DIR, keeping the one before as DIR.prev, then diffs the two into
    DIR/determinism.json.

    A complete run replaces DIR. A partial run (`--only`) is merged into a
    copy of DIR instead: its screens' shots replace theirs and every other
    shot is kept, so DIR always holds a complete set and only the recaptured
    shots are compared, each against the previous complete capture of the
    same screen. Each shot records the APK it was taken with; the diff says
    whether both sides came from the same one (a determinism check) or not
    (a change diff).
    """
    staged, cur = Path(args.staged), Path(args.dir)
    prev = cur.with_name(cur.name + ".prev")
    new = json.loads((staged / "manifest.json").read_text())
    have_cur = (cur / "manifest.json").exists()
    if new.get("only") and have_cur:
        spec = json.loads(Path(args.screens).read_text())
        order = {s["id"]: i for i, s in enumerate(spec["screens"])}
        merged = cur.with_name(cur.name + ".merged")
        if merged.exists():
            shutil.rmtree(merged)
        shutil.copytree(cur, merged)
        base = json.loads((merged / "manifest.json").read_text())
        redone = {s["screen"] for s in new["shots"]}
        for shot in base["shots"]:
            if shot["screen"] in redone and shot.get("file"):
                (merged / shot["file"]).unlink(missing_ok=True)
        for shot in new["shots"]:
            if shot.get("file"):
                shutil.copy2(staged / shot["file"], merged / shot["file"])
        kept = [s for s in base["shots"] if s["screen"] not in redone]
        base["shots"] = sorted(kept + new["shots"], key=lambda s: order.get(s["screen"], 1e9))
        base["unsettled"] = [i for i in base.get("unsettled", [])
                             if not any(s["id"] == i for s in new["shots"])] + new["unsettled"]
        base.setdefault("merged", []).append({k: new.get(k) for k in (
            "apk", "apk_sha256", "source", "only", "device", "seconds")} | {"screens": sorted(redone)})
        (merged / "manifest.json").write_text(json.dumps(base, indent=2) + "\n")
        shutil.rmtree(staged)
        staged = merged
        compared = [s for s in new["shots"] if s.get("file")]
    else:
        compared = [s for s in new["shots"] if s.get("file")]
    if have_cur:
        if prev.exists():
            shutil.rmtree(prev)
        cur.rename(prev)
    staged.rename(cur)
    log(f"::: {cur}: {'merged ' + str(len(compared)) + ' shots' if new.get('only') and have_cur else 'replaced'}")
    if not have_cur:
        return
    old = {s["id"]: s for s in json.loads((prev / "manifest.json").read_text())["shots"]}
    rows, counts, apks = [], {"identical": 0, "near_identical": 0, "match": 0, "different": 0}, set()
    for shot in compared:
        before = old.get(shot["id"])
        if not before or not before.get("file"):
            rows.append({"file": shot["file"], "status": "new"})
            counts["different"] += 1
            continue
        apks.add(before.get("apk_sha256") == shot.get("apk_sha256"))
        c = report.compare(Image.open(prev / before["file"]), Image.open(cur / shot["file"]))
        v = c["verdict"] if c["verdict"] != "size_differs" else "different"
        counts[v] += 1
        if v != "identical":
            rows.append({"file": shot["file"], "status": v, **c})
    same_apk = apks == {True} if apks else None
    kind = "determinism" if same_apk else "change diff (other APK)" if same_apk is False else "mixed APKs"
    summary = {"a": str(prev), "b": str(cur), "compared": len(compared), "same_apk": same_apk,
               **counts, "details": rows}
    (cur / "determinism.json").write_text(json.dumps(summary, indent=2) + "\n")
    log(f"::: {kind}: {len(compared)} shots vs the previous set: {counts['identical']} identical, "
        f"{counts['near_identical']} near-identical, {counts['match']} match, "
        f"{counts['different']} different")
    for r in rows:
        log(f"    {r['file']}: {r['status']}"
            + (f" {r['visibly_differing']} visible px, bbox {r['visible_bbox']}" if r.get("same_size") else ""))


CAPTURES = {"screen", "scroll", "cards", "slides"}
KINDS = {"list", "detail", "edit", "edit_new", "settings", "about", "intro"}


def validate(args: argparse.Namespace) -> None:
    """Static checks of screens.json against the dataset (T1)."""
    spec = json.loads(Path(args.screens).read_text())
    dataset = json.loads((Path(args.fixtures) / "dataset.json").read_text())
    slugs = {h["slug"] for h in dataset["habits"]}
    errors = []
    base = set(spec["base_state"]) - {"about"}
    if base != set(spec["state_keys"]):
        errors.append(f"base_state keys {sorted(base)} != state_keys {sorted(spec['state_keys'])}")
    for name in spec["cards"] + ["detail.scroll"]:
        el = spec["elements"].get(name)
        if not el or not el.get("upstream") or not el.get("ours"):
            errors.append(f"element {name} needs upstream and ours ids")
    seen = set()
    for s in spec["screens"]:
        sid = s.get("id", "?")
        if sid in seen:
            errors.append(f"duplicate screen id {sid}")
        seen.add(sid)
        if not re.fullmatch(r"[a-z0-9_]+(\.[a-z0-9_]+)*", sid):
            errors.append(f"{sid}: ids are dot-separated lower_snake words")
        if s.get("screen") not in KINDS:
            errors.append(f"{sid}: unknown screen kind {s.get('screen')}")
        if s.get("capture") not in CAPTURES:
            errors.append(f"{sid}: unknown capture mode {s.get('capture')}")
        if s.get("screen") in ("detail", "edit") and s.get("habit") not in slugs:
            errors.append(f"{sid}: habit {s.get('habit')!r} is not in the dataset")
        if s.get("screen") == "edit_new" and s.get("habit_type") not in ("yes_no", "numerical"):
            errors.append(f"{sid}: habit_type must be yes_no or numerical")
        for k in s.get("state", {}):
            if k not in spec["state_keys"]:
                errors.append(f"{sid}: unknown state key {k}")
        if not s.get("describe"):
            errors.append(f"{sid}: needs a describe")
    if errors:
        sys.exit("screens.json:\n  " + "\n  ".join(errors))
    print(f"screens.json ok: {len(spec['screens'])} screens, {len(slugs)} habits")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    v = sub.add_parser("validate", help="check screens.json against the dataset")
    v.add_argument("--screens", required=True)
    v.add_argument("--fixtures", required=True)
    c = sub.add_parser("capture", help="prepare the device, install, load the dataset, screenshot")
    c.add_argument("--app", choices=sorted(ADAPTERS), required=True)
    c.add_argument("--apk", help="APK to install (omit to keep the installed one)")
    c.add_argument("--source", default=None, help="provenance recorded in the manifest")
    c.add_argument("--serial", default="emulator-5590")
    c.add_argument("--screens", required=True)
    c.add_argument("--fixtures", required=True, help="dir with dataset.json and the .db")
    c.add_argument("--out", required=True)
    c.add_argument("--only", help="regex over screen ids")
    p = sub.add_parser("promote", help="make a staged run the current set; diff it against the last")
    p.add_argument("--staged", required=True, help="the run's --out")
    p.add_argument("--dir", required=True, help="the current set (upstream/ or ours/)")
    p.add_argument("--screens", required=True)
    args = ap.parse_args()
    if args.cmd == "capture":
        capture(args)
    elif args.cmd == "validate":
        validate(args)
    elif args.cmd == "promote":
        promote(args)


if __name__ == "__main__":
    try:
        main()
    except AdbError as e:
        sys.exit(f"parity: {e}")
