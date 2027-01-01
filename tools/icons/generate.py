#!/usr/bin/env python3
"""The apps' icons from Fluent System Icons (design/icons.json).

    tools/icons/generate.py <package dir>

<package dir> is @fluentui/svg-icons unpacked at the version icons.json
names (`npm pack @fluentui/svg-icons@<version>`, then tar xzf: its
package/ folder). Writes, for every entry:

- Android: android/app/src/main/res/drawable/<name>.xml, a VectorDrawable
  of the icon's one path, black (Compose's Icon tints it);
- Apple: apple/Hearth/Assets.xcassets/Icons/<name>.imageset, the SVG kept
  as a vector and drawn as a template (SwiftUI tints it).

- Linux (Hearth Desktop): the "desktop_linux" list as GTK symbolic icons,
  desktop/linux/data/icons/scalable/actions/<name>-symbolic.svg (GTK
  recolours them to the text colour), and for each name in
  "desktop_linux_frames" its turning frames <name>-<n>-symbolic.svg.

The "talk" list goes the same way into Hearth Talk's own folders
(android/talk/src/main/res/drawable, apple/Talk/Assets.xcassets/Icons):
each app ships only the icons it draws. The "shared" list goes into
Android's shared module alone (android/shared: sign-in). The
"desktop_mac" list goes into the Mac's Hearth Desktop catalog alone
(apple/Desktop/Assets.xcassets/Icons: the menu bar's template icons and the
sync screens'), which only the Mac target compiles.

An entry "hearth:<file>" is one of Hearth's own line icons for calls and
meetings (design/call-icons/<file>.svg, the web's drawings): a path of
1.5 wide lines with round ends, stroked and not filled.

Hearth Desktop for Windows (desktop/windows/App), from the "windows" and
"windows_tray" lists, at Windows' own 20 px size:

- Icons/FluentIcons.g.cs: each icon's path data as a constant, drawn by
  the app's PathIcon in the text colour;
- Assets/Tray/<state>[-<frame>]-<dark|light>.ico: the notification-area
  icon of each tray state at 16 to 64 px (rsvg-convert draws them), white
  for a dark taskbar and near black for a light one; the badges are
  composed here (paused's pause, attention's badge in the accent, the
  only colour, and syncing's arrows turned in four frames);
- Assets/Hearth.ico and the package's logos (Square44x44Logo,
  Square150x150Logo, StoreLogo) from the Apple app's 1024 px icon, so
  every platform shows the same mark.

Every Fluent icon is a single <path> in a square box of its size; one that
is not stops the script rather than being drawn wrong. Drawables named in
icons.json are owned by this script: edit the list, never the files.
"""
import io
import json
import pathlib
import re
import shutil
import struct
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

# Each list of icons.json and the two folders it is written into.
TARGETS = {
    "icons": (ROOT / "android/app/src/main/res/drawable", ROOT / "apple/Hearth/Assets.xcassets/Icons"),
    "talk": (ROOT / "android/talk/src/main/res/drawable", ROOT / "apple/Talk/Assets.xcassets/Icons"),
    # Android's shared library module (sign-in); no Apple folder.
    "shared": (ROOT / "android/shared/src/main/res/drawable", None),
    # The Mac's Hearth Desktop (menu bar and sync screens); no Android folder.
    "desktop_mac": (None, ROOT / "apple/Desktop/Assets.xcassets/Icons"),
    # Talk's icons only the iPhone draws, put beside "talk"'s (so after it).
    "talk_apple": (None, ROOT / "apple/Talk/Assets.xcassets/Icons"),
}


def path_of(svg: str, name: str, size: int = 24) -> str:
    """The one path's data, after checking the icon is that simple."""
    if f'viewBox="0 0 {size} {size}"' not in svg:
        sys.exit(f"{name}: not a {size}x{size} icon")
    paths = re.findall(r'<path d="([^"]+)"', svg)
    if len(paths) != 1 or re.search(r"<(g|circle|rect|ellipse)\b|transform=|fill-rule", svg):
        sys.exit(f"{name}: not a single plain path")
    return paths[0]


# Hearth's own call icons, and the frame every one of them is drawn in.
OWN = ROOT / "design/call-icons"
OWN_FRAME = re.compile(
    r'<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor"'
    r' stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">'
    r'<path d="([^"]+)"(?: transform="rotate\((\d+) 12 12\)")?/></svg>\s*'
)


def own(file: str) -> tuple[str, str | None]:
    """One of Hearth's own icons: its lines, and the degrees it is turned."""
    found = OWN_FRAME.fullmatch((OWN / f"{file}.svg").read_text())
    if not found:
        sys.exit(f"{file}: not a line icon of the call set")
    return found[1], found[2]


def android_own(drawable: pathlib.Path, name: str, file: str) -> None:
    """A line icon as a VectorDrawable, stroked in black (tinted when drawn)."""
    data, turn = own(file)
    path = (
        '<path android:strokeColor="#FF000000" android:strokeWidth="1.5" android:strokeLineCap="round"'
        f' android:strokeLineJoin="round" android:pathData="{data}" />'
    )
    if turn:
        path = f'<group android:rotation="{turn}" android:pivotX="12" android:pivotY="12">{path}</group>'
    drawable.mkdir(parents=True, exist_ok=True)
    (drawable / f"{name}.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        f"<!-- Hearth's own call icon {file} (design/call-icons).\n"
        "     Generated by tools/icons/generate.py from design/icons.json. -->\n"
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        '    android:width="24dp" android:height="24dp" android:viewportWidth="24" android:viewportHeight="24"\n'
        '    android:autoMirrored="false">\n'
        f"    {path}\n"
        "</vector>\n"
    )


def android(drawable: pathlib.Path, name: str, fluent: str, data: str, version: str) -> None:
    drawable.mkdir(parents=True, exist_ok=True)
    (drawable / f"{name}.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        f"<!-- Fluent System Icons {fluent} (Microsoft, MIT; @fluentui/svg-icons {version}).\n"
        "     Generated by tools/icons/generate.py from design/icons.json. -->\n"
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        '    android:width="24dp" android:height="24dp" android:viewportWidth="24" android:viewportHeight="24"\n'
        '    android:autoMirrored="false">\n'
        f'    <path android:fillColor="#FF000000" android:pathData="{data}" />\n'
        "</vector>\n"
    )


def apple(iconset: pathlib.Path, name: str, svg: str) -> None:
    """An image set of one vector, tinted where it is drawn."""
    d = iconset / f"{name}.imageset"
    d.mkdir(parents=True, exist_ok=True)
    (d / f"{name}.svg").write_text(svg)
    (d / "Contents.json").write_text(json.dumps({
        "images": [{"filename": f"{name}.svg", "idiom": "universal"}],
        "info": {"author": "xcode", "version": 1},
        "properties": {"preserves-vector-representation": True, "template-rendering-intent": "template"},
    }, indent=2) + "\n")


# Hearth Desktop for Linux: one folder, the app's resources, rebuilt whole.
LINUX_ICONS = ROOT / "desktop/linux/data/icons/scalable/actions"


def linux(name: str, fluent: str, data: str, version: str, frames: int) -> None:
    """A GTK symbolic icon, and its turning frames when asked for: frame n
    is turned n * 180 / frames degrees about the centre (the icons that
    turn are the same after half a turn, so the last frame leads back to
    the first)."""
    def svg(body: str) -> str:
        return (
            f"<!-- Fluent System Icons {fluent} (Microsoft, MIT; @fluentui/svg-icons {version}).\n"
            "     Generated by tools/icons/generate.py from design/icons.json. -->\n"
            f'<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">{body}</svg>\n'
        )
    (LINUX_ICONS / f"{name}-symbolic.svg").write_text(svg(f'<path d="{data}"/>'))
    for n in range(frames):
        turn = n * 180 // frames
        (LINUX_ICONS / f"{name}-{n}-symbolic.svg").write_text(
            svg(f'<path transform="rotate({turn} 12 12)" d="{data}"/>')
        )


# Hearth Desktop for Windows (desktop/windows/App).
WINDOWS_APP = ROOT / "desktop/windows/App"
# Sizes of each tray .ico: the small icon at 100% to 400% scaling.
TRAY_SIZES = (16, 20, 24, 32, 40, 48, 64)
# The taskbar's two themes: the glyph's colour and the accent (design.md:
# Hearth's blue, its dark-theme tone on the dark taskbar).
TRAY_THEMES = {"dark": ("#ffffff", "#2e99d3"), "light": ("#1a1a1a", "#006da9")}
# Fluent's badge on a 20 px icon: a circle of radius 4.5 at (13.5, 13.5),
# the shape beside it cut back to radius 5.75; 5.25 lies in the gap.
BADGE = 'cx="13.5" cy="13.5" r="5.25"'
# Paused's badge: the circle with two bars cut out of it.
PAUSE_BADGE = "M9 13.5a4.5 4.5 0 1 0 9 0a4.5 4.5 0 1 0-9 0Z M11.75 11.5h1v4h-1Z M14.25 11.5h1v4h-1Z"
# Syncing turns its badge's arrows: the arrows repeat every 180 degrees.
SYNC_FRAMES = (0, 45, 90, 135)


def tray_svgs(state: str, data: str, fg: str, accent: str) -> dict[str, str]:
    """The SVG of each frame of a tray state ('' for a still icon)."""
    defs = (
        f'<defs><clipPath id="in"><circle {BADGE}/></clipPath>'
        f'<mask id="out"><rect width="20" height="20" fill="#fff"/><circle {BADGE} fill="#000"/></mask></defs>'
    )
    cloud = f'<path fill="{fg}" mask="url(#out)" d="{data}"/>'
    badge = f'<path fill="{{}}" clip-path="url(#in)" d="{data}"/>'
    if state == "attention":
        bodies = {"": cloud + badge.format(accent)}
    elif state == "paused":
        bodies = {"": cloud + f'<path fill="{fg}" fill-rule="evenodd" d="{PAUSE_BADGE}"/>'}
    elif state == "syncing":
        bodies = {
            str(i): cloud + f'<g transform="rotate({angle} 13.5 13.5)">{badge.format(fg)}</g>'
            for i, angle in enumerate(SYNC_FRAMES)
        }
    else:
        bodies = {"": f'<path fill="{fg}" d="{data}"/>'}
    head = '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20">'
    return {frame: head + defs + body + "</svg>" for frame, body in bodies.items()}


def png_of_svg(svg: str, size: int) -> bytes:
    """rsvg-convert's drawing of `svg` at `size` px square."""
    return subprocess.run(
        ["rsvg-convert", "-w", str(size), "-h", str(size)], input=svg.encode(), capture_output=True, check=True
    ).stdout


def ico(pngs: list[tuple[int, bytes]]) -> bytes:
    """An .ico holding PNG images (Windows Vista on reads them)."""
    head = struct.pack("<HHH", 0, 1, len(pngs))
    offset = 6 + 16 * len(pngs)
    entries, blobs = b"", b""
    for size, png in pngs:
        side = 0 if size >= 256 else size
        entries += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(png), offset + len(blobs))
        blobs += png
    return head + entries + blobs


# How many numbers each path command takes.
PATH_ARGS = {"m": 2, "l": 2, "h": 1, "v": 1, "c": 6, "s": 4, "q": 4, "t": 2, "a": 7, "z": 0}
NUMBER = re.compile(r"[\s,]*([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)")
FLAG = re.compile(r"[\s,]*([01])")


def closed_moves(data: str) -> str:
    """`data` with each relative move after a closed figure made absolute.

    SVG measures such a move from the closed figure's start, WinUI from
    its last point: left as they are, the figures after the first land in
    the wrong place and fill half the icon.
    """
    out, at = [], 0
    x = y = start_x = start_y = 0.0
    closed = False
    while at < len(data):
        command = data[at]
        if command.isspace():
            at += 1
            continue
        if command.lower() not in PATH_ARGS:
            sys.exit(f"not a path command: {data[at:]}")
        begin, at = at, at + 1
        kind, relative = command.lower(), command.islower()
        count, rows = PATH_ARGS[kind], []
        while count:
            row, end = [], at
            for i in range(count):
                found = (FLAG if kind == "a" and i in (3, 4) else NUMBER).match(data, end)
                if not found:
                    break
                row.append(float(found[1]))
                end = found.end()
            if len(row) < count:
                break
            rows.append((row, at, end))
            at = end
        for n, (row, _, _) in enumerate(rows):
            if kind == "h":
                x = row[0] + (x if relative else 0)
            elif kind == "v":
                y = row[0] + (y if relative else 0)
            else:
                x, y = row[-2] + (x if relative else 0), row[-1] + (y if relative else 0)
            if kind == "m" and n == 0:
                start_x, start_y = x, y
        text = data[begin:at]
        if kind == "m" and relative and closed:
            text = f"M{start_x:.4g} {start_y:.4g}"
            if len(rows) > 1:
                text += "l" + data[rows[1][1]:at].lstrip(" ,")
        if kind == "z":
            x, y = start_x, start_y
        closed = kind == "z"
        out.append(text)
    return "".join(out)


def windows(icons_dir: pathlib.Path, spec: dict) -> None:
    """The Windows app's icon constants, tray icons, app icon and logos."""
    version = spec["version"]
    lines = [
        "// <auto-generated>",
        f"// Fluent System Icons (Microsoft, MIT; @fluentui/svg-icons {version}), 20 px.",
        "// Generated by tools/icons/generate.py from design/icons.json (\"windows\"); never edit.",
        "// </auto-generated>",
        "namespace Hearth.Desktop.Icons;",
        "",
        "/// <summary>The app's icons as path data in a 20 x 20 box (PathIcon draws them).</summary>",
        "internal static class FluentIcons",
        "{",
    ]
    for name, fluent in spec["windows"].items():
        data = path_of((icons_dir / f"{fluent}.svg").read_text(), fluent, 20)
        lines.append(f"    /// <summary>{fluent}</summary>")
        lines.append(f'    public const string {name} = "{closed_moves(data)}";')
    lines.append("}")
    (WINDOWS_APP / "Icons").mkdir(parents=True, exist_ok=True)
    (WINDOWS_APP / "Icons/FluentIcons.g.cs").write_text("\n".join(lines) + "\n")

    tray = WINDOWS_APP / "Assets/Tray"
    shutil.rmtree(tray, ignore_errors=True)
    tray.mkdir(parents=True)
    for state, fluent in spec["windows_tray"].items():
        data = path_of((icons_dir / f"{fluent}.svg").read_text(), fluent, 20)
        for theme, (fg, accent) in TRAY_THEMES.items():
            for frame, svg in tray_svgs(state, data, fg, accent).items():
                stem = f"{state}-{frame}" if frame else state
                (tray / f"{stem}-{theme}.ico").write_bytes(ico([(n, png_of_svg(svg, n)) for n in TRAY_SIZES]))

    # The app's mark, as every platform shows it.
    from PIL import Image

    source = Image.open(ROOT / "apple/Hearth/Assets.xcassets/AppIcon.appiconset/icon-1024.png").convert("RGBA")

    def png(size: int) -> bytes:
        out = io.BytesIO()
        source.resize((size, size), Image.LANCZOS).save(out, "PNG", optimize=True)
        return out.getvalue()

    assets = WINDOWS_APP / "Assets"
    (assets / "Hearth.ico").write_bytes(ico([(n, png(n)) for n in (16, 20, 24, 32, 40, 48, 64, 256)]))
    for name, size in (("Square44x44Logo", 44), ("Square150x150Logo", 150), ("StoreLogo", 50)):
        (assets / f"{name}.png").write_bytes(png(size))
        (assets / f"{name}.scale-200.png").write_bytes(png(size * 2))
    print(f"windows: {len(spec['windows'])} icons, {len(spec['windows_tray'])} tray states written")


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    icons_dir = pathlib.Path(sys.argv[1]) / "icons"
    spec = json.loads((ROOT / "design/icons.json").read_text())
    for key, (drawable, iconset) in TARGETS.items():
        # The Apple folder is the script's alone: rebuilt whole, so a name
        # dropped from the list leaves no stale icon behind.
        if iconset is not None and key != "talk_apple":
            shutil.rmtree(iconset, ignore_errors=True)
            iconset.mkdir(parents=True)
            (iconset / "Contents.json").write_text(json.dumps({"info": {"author": "xcode", "version": 1}, "properties": {"provides-namespace": False}}, indent=2) + "\n")
        for name, fluent in spec[key].items():
            if fluent.startswith("hearth:"):
                file = fluent.removeprefix("hearth:")
                if drawable is not None:
                    android_own(drawable, name, file)
                if iconset is not None:
                    # Black, as an asset catalogue knows no currentColor.
                    apple(iconset, name, (OWN / f"{file}.svg").read_text().replace("currentColor", "#000"))
                continue
            data = path_of((icons_dir / f"{fluent}.svg").read_text(), fluent)
            if drawable is not None:
                android(drawable, name, fluent, data, spec["version"])
            if iconset is not None:
                apple(iconset, name, f'<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{data}"/></svg>\n')
        print(f"{key}: {len(spec[key])} icons written")
    shutil.rmtree(LINUX_ICONS, ignore_errors=True)
    LINUX_ICONS.mkdir(parents=True)
    frames = spec["desktop_linux_frames"]
    for name, fluent in spec["desktop_linux"].items():
        data = path_of((icons_dir / f"{fluent}.svg").read_text(), fluent)
        linux(name, fluent, data, spec["version"], frames.get(name, 0))
    print(f"desktop_linux: {len(spec['desktop_linux'])} icons written")
    windows(icons_dir, spec)

if __name__ == "__main__":
    main()
