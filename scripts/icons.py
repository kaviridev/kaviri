# Source of the built-in icon art. Run `python3 scripts/icons.py src/icons.rs` after editing.
#
# Every icon is the inside of a 100 unit tile. `ID` is replaced with a prefix unique to the
# page, and the caller defines `IDsh` (a soft drop shadow for a subject) and `IDsl`
# (a tight contact shadow). The tile itself is clipped and lit by the caller.
#
# The look being aimed at is the current macOS icon language: a tile with a soft top light,
# a subject built from a few layers with their own lighting, a bright rim along each top
# edge and a dark one along the bottom, sitting on a short soft shadow. All of it is
# kaviri's own drawing; none of it is any vendor's icon.
import sys

def lg(id, *stops, x2=0, y2=1, x1=0, y1=0):
    s = "".join(f'<stop offset="{o}" stop-color="{c}"{f" stop-opacity={chr(34)}{a}{chr(34)}" if a is not None else ""}/>'
                for o, c, *rest in stops for a in [rest[0] if rest else None])
    return f'<linearGradient id="ID{id}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{s}</linearGradient>'

def rg(id, cx, cy, r, *stops, fx=None, fy=None):
    s = "".join(f'<stop offset="{o}" stop-color="{c}"{f" stop-opacity={chr(34)}{a}{chr(34)}" if a is not None else ""}/>'
                for o, c, *rest in stops for a in [rest[0] if rest else None])
    f = f' fx="{fx}" fy="{fy}"' if fx is not None else ""
    return f'<radialGradient id="ID{id}" cx="{cx}" cy="{cy}" r="{r}"{f}>{s}</radialGradient>'

def tile(top, bottom, glow="#fff", glow_a=".35"):
    """A tile fill: a vertical gradient with a soft light from above."""
    return (lg("bg", (0, top), (1, bottom)) + rg("bgl", .5, -.05, .75, (0, glow, glow_a), (1, glow, 0)),
            '<rect width="100" height="100" fill="url(#IDbg)"/><rect width="100" height="100" fill="url(#IDbgl)"/>')

ICONS = {}

# ---------------------------------------------------------------- files: a folder
# A folder is never on a tile: macOS draws folders as the bare shape, standing on the dock
# the way the Trash does. So this one fills the canvas and is listed in BARE, which tells
# the caller to skip the tile's clip and rim. A soft blue back with its tab, a lighter
# front panel that sits a little in front of it, a bright lip along the front's top edge.
ICONS["files"] = ("<defs>"
    + lg("fb", (0, "#56b0f2"), (1, "#3a92e0"))
    + lg("ff", (0, "#a9dcff"), (.12, "#8fd0fd"), (1, "#62b5f4"))
    + lg("fs", (0, "#000", ".18"), (1, "#000", "0"))
    + lg("fe", (0, "#000", "0"), (1, "#1f6fc2", ".35"))
    + "</defs>"
    + '<g filter="url(#IDsh)">'
    # back panel and its tab, one shape
    '<path d="M6 21.5a5.5 5.5 0 0 1 5.5-5.5h22.6a5.5 5.5 0 0 1 4.3 2.1l2.7 3.4a3.3 3.3 0 0 0 2.6 1.3h44.8A5.5 5.5 0 0 1 94 28.3V80a6 6 0 0 1-6 6H12a6 6 0 0 1-6-6z" fill="url(#IDfb)"/>'
    # the shadow the front panel casts on the back
    '<path d="M6 30h88v6H6z" fill="url(#IDfs)"/>'
    # front panel
    '<path d="M6 34.5a5 5 0 0 1 5-5h78a5 5 0 0 1 5 5V80a6 6 0 0 1-6 6H12a6 6 0 0 1-6-6z" fill="url(#IDff)"/>'
    '<path d="M6 60h88v20a6 6 0 0 1-6 6H12a6 6 0 0 1-6-6z" fill="url(#IDfe)"/>'
    # the lip: a bright line along the front's top edge
    '<path d="M11 30.2h78a4.4 4.4 0 0 1 4.3 3.5" fill="none" stroke="#e4f4ff" stroke-width="1.1" stroke-linecap="round"/>'
    '<path d="M6.7 33.7A4.4 4.4 0 0 1 11 30.2" fill="none" stroke="#e4f4ff" stroke-width="1.1" stroke-linecap="round" stroke-opacity=".8"/>'
    "</g>")

# ---------------------------------------------------------------- browser: a glossy globe
d, b = tile("#ffffff", "#e2e6ec")
ICONS["browser"] = ("<defs>" + d
    + lg("ring", (0, "#fbfcfd"), (1, "#b9c2cd"))
    + rg("sp", .38, .3, .85, (0, "#a5ecff"), (.35, "#38a8f7"), (.75, "#1166d8"), (1, "#0a3f9c"))
    + rg("land", .4, .3, .9, (0, "#b6f08a"), (1, "#3fa94a"))
    + lg("gl", (0, "#fff", ".75"), (1, "#fff", "0"))
    + "</defs>" + b
    + '<g filter="url(#IDsh)"><circle cx="50" cy="50" r="35" fill="url(#IDring)"/>'
    '<circle cx="50" cy="50" r="35" fill="none" stroke="#8d98a6" stroke-opacity=".5" stroke-width=".6"/></g>'
    '<circle cx="50" cy="50" r="30.5" fill="url(#IDsp)"/>'
    '<g fill="url(#IDland)" opacity=".95">'
    '<path d="M33 33c5-4 12-5 16-3 3 2 1 6-3 7-3 1-4 4-2 7 2 4-1 8-6 8-4 0-6-3-7-7-1-5-1-9 2-12z"/>'
    '<path d="M58 44c4-2 10-1 13 3 2 4 1 10-3 14-3 3-6 6-9 5-3-1-3-5-2-8 1-4-3-6-3-9 0-2 2-4 4-5z"/>'
    '<path d="M60 24c3 0 7 2 9 5-2 1-6 0-8-1-2-1-3-4-1-4z"/>'
    "</g>"
    '<g fill="none" stroke="#fff" stroke-opacity=".35" stroke-width=".8">'
    '<ellipse cx="50" cy="50" rx="13" ry="30.5"/><path d="M19.5 50h61M23 35h54M23 65h54"/></g>'
    '<ellipse cx="44" cy="31" rx="19" ry="10" fill="url(#IDgl)"/>'
    '<circle cx="50" cy="50" r="30.5" fill="none" stroke="#062e78" stroke-opacity=".35" stroke-width="1"/>')

# ---------------------------------------------------------------- mail: an envelope on blue
d, b = tile("#5cc4ff", "#0b5fe0")
ICONS["mail"] = ("<defs>" + d
    + lg("en", (0, "#ffffff"), (1, "#e6edf6"))
    + lg("fl", (0, "#f4f7fb"), (1, "#d4deea"))
    + lg("in", (0, "#c9d6e6"), (1, "#eef3f9"))
    + "</defs>" + b
    + '<g filter="url(#IDsh)">'
    '<rect x="15" y="27" width="70" height="48" rx="6" fill="url(#IDen)"/>'
    '<path d="M18 73 44 51a9 9 0 0 1 12 0l26 22" fill="url(#IDin)" opacity=".85"/>'
    '<path d="M18 73 44 51a9 9 0 0 1 12 0l26 22" fill="none" stroke="#b5c4d8" stroke-width=".9"/>'
    '<path d="M15.5 31a5.5 5.5 0 0 1 2.4-3.4L46 49.6a6.5 6.5 0 0 0 8 0l28.1-22a5.5 5.5 0 0 1 2.4 3.4L56 54a9.5 9.5 0 0 1-12 0z" fill="url(#IDfl)"/>'
    '<path d="M17.9 27.6 46 49.6a6.5 6.5 0 0 0 8 0l28.1-22" fill="none" stroke="#9fb2cb" stroke-width=".9"/>'
    '<rect x="15" y="27" width="70" height="48" rx="6" fill="none" stroke="#fff" stroke-opacity=".9" stroke-width=".8"/>'
    "</g>")

# ---------------------------------------------------------------- chat: a speech bubble on green
d, b = tile("#72ef90", "#12a83c")
ICONS["chat"] = ("<defs>" + d
    + lg("bu", (0, "#ffffff"), (1, "#e4f7e9"))
    + "</defs>" + b
    + '<g filter="url(#IDsh)">'
    '<path d="M50 20c20 0 35 12.6 35 28.2S70 76.4 50 76.4c-4.6 0-9-.7-13-1.9-3.8 3.4-9.4 6.2-16.5 6.7 3.4-3.2 5.4-6.6 6-10.4C19.3 65.6 15 57.4 15 48.2 15 32.6 30 20 50 20z" fill="url(#IDbu)"/>'
    '<path d="M24 38c4-8 14-13.5 26-13.5" fill="none" stroke="#fff" stroke-width="1.6" stroke-linecap="round" opacity=".9"/>'
    "</g>")

# ---------------------------------------------------------------- music: a note on red
d, b = tile("#ff7891", "#e8173d")
ICONS["music"] = ("<defs>" + d
    + lg("nt", (0, "#ffffff"), (1, "#ffe1e7"))
    + "</defs>" + b
    + '<g filter="url(#IDsh)" fill="url(#IDnt)">'
    '<path d="M40 30.5a3 3 0 0 1 2.3-2.9l32-7.4A3 3 0 0 1 78 23.1V63h-6.5V36.6L46.5 42.4V71H40z"/>'
    '<ellipse cx="33" cy="71.5" rx="10" ry="7.6" transform="rotate(-18 33 71.5)"/>'
    '<ellipse cx="65" cy="63.5" rx="10" ry="7.6" transform="rotate(-18 65 63.5)"/>'
    "</g>"
    '<path d="M42.5 30 74.5 22.6" stroke="#fff" stroke-width="1" stroke-linecap="round" opacity=".9"/>')

# ---------------------------------------------------------------- photos: a flower of translucent petals
d, b = tile("#ffffff", "#ebebf0")
petals = [("#ffcf3a", "#ff9f0a"), ("#ff9f43", "#ff5f1f"), ("#ff6b8b", "#e8336a"), ("#d67cff", "#a149e8"),
          ("#7f8cff", "#4f5bf0"), ("#4fc2ff", "#1e8ef2"), ("#5fe07a", "#24b24a"), ("#c8ee4a", "#8fcf22")]
pd = "".join(lg(f"p{i}", (0, a), (1, c)) for i, (a, c) in enumerate(petals))
pg = "".join(f'<ellipse cx="50" cy="30.5" rx="10.5" ry="17.5" fill="url(#IDp{i})" opacity=".88" transform="rotate({i*45} 50 50)"/>'
             for i in range(8))
ICONS["photos"] = ("<defs>" + d + pd + "</defs>" + b
    + f'<g filter="url(#IDsl)" style="mix-blend-mode:multiply">{pg}</g>')

# ---------------------------------------------------------------- calendar: today's date
d, b = tile("#ffffff", "#f0f0f4")
ICONS["calendar"] = ("<defs>" + d + "</defs>" + b
    + '<text x="50" y="32" text-anchor="middle" font-family="-apple-system, BlinkMacSystemFont, Inter, Helvetica, Arial, sans-serif" font-size="15" font-weight="600" letter-spacing=".5" fill="#ff3b30">TUE</text>'
    '<text x="50" y="80" text-anchor="middle" font-family="-apple-system, BlinkMacSystemFont, Inter, Helvetica, Arial, sans-serif" font-size="52" font-weight="300" fill="#1d1d1f">9</text>')

# ---------------------------------------------------------------- notes: a ruled pad
d, b = tile("#fffefa", "#f1efe6")
ICONS["notes"] = ("<defs>" + d
    + lg("top", (0, "#ffe680"), (1, "#ffc61a"))
    + lg("ts", (0, "#000", ".14"), (1, "#000", "0"))
    + "</defs>" + b
    + '<rect width="100" height="31" fill="url(#IDtop)"/>'
    '<rect y="31" width="100" height="5" fill="url(#IDts)"/>'
    '<path d="M0 31h100" stroke="#d9a400" stroke-width=".8"/>'
    + "".join(f'<circle cx="{x}" cy="31" r="1.1" fill="#b58900" opacity=".55"/>' for x in range(8, 100, 7))
    + '<g stroke="#d5d3cc" stroke-width="1.1">'
    + "".join(f'<path d="M14 {y}h72"/>' for y in (47, 58, 69, 80))
    + "</g>"
    '<path d="M14 47h50M14 58h62M14 69h40" stroke="#8a8780" stroke-width="2.4" stroke-linecap="round" opacity=".55"/>')

# ---------------------------------------------------------------- settings: machined gears
d, b = tile("#d2d6dc", "#868d97")
teeth = "".join(f'<rect x="46" y="11" width="8" height="12" rx="2" transform="rotate({i*30} 50 50)"/>' for i in range(12))
ICONS["settings"] = ("<defs>" + d
    + lg("gm", (0, "#6d747e"), (1, "#2c3138"))
    + rg("gi", .5, .4, .7, (0, "#f4f6f8"), (.7, "#c3c9d0"), (1, "#8c949e"))
    + lg("hb", (0, "#3a4048"), (1, "#151719"))
    + "</defs>" + b
    + f'<g filter="url(#IDsh)"><g fill="url(#IDgm)">{teeth}<circle cx="50" cy="50" r="31"/></g>'
    '<circle cx="50" cy="50" r="31" fill="none" stroke="#9aa1ab" stroke-opacity=".55" stroke-width=".8"/>'
    '<circle cx="50" cy="50" r="23" fill="url(#IDgi)"/>'
    '<circle cx="50" cy="50" r="23" fill="none" stroke="#fff" stroke-opacity=".7" stroke-width=".8"/>'
    + "".join(f'<path d="M50 30v7" stroke="#7d858f" stroke-width="2.2" stroke-linecap="round" transform="rotate({i*45} 50 50)"/>' for i in range(8))
    + '<circle cx="50" cy="50" r="9" fill="url(#IDhb)"/>'
    '<circle cx="50" cy="50" r="9" fill="none" stroke="#fff" stroke-opacity=".25" stroke-width=".8"/>'
    "</g>")

# ---------------------------------------------------------------- terminal: a prompt on a dark screen
d, b = tile("#505056", "#1c1c1f", glow_a=".18")
ICONS["terminal"] = ("<defs>" + d
    + lg("sc", (0, "#16161a"), (1, "#050506"))
    + lg("bz", (0, "#6b6b72"), (1, "#2c2c30"))
    + "</defs>" + b
    + '<g filter="url(#IDsh)"><rect x="12" y="16" width="76" height="66" rx="8" fill="url(#IDbz)"/>'
    '<rect x="15" y="19" width="70" height="60" rx="5.5" fill="url(#IDsc)"/></g>'
    '<path d="M24 34l11 8-11 8" fill="none" stroke="#f2f2f2" stroke-width="4.4" stroke-linecap="round" stroke-linejoin="round"/>'
    '<path d="M41 52h18" stroke="#f2f2f2" stroke-width="4.4" stroke-linecap="round"/>'
    '<rect x="15" y="19" width="70" height="60" rx="5.5" fill="none" stroke="#fff" stroke-opacity=".08" stroke-width="1"/>')

# ---------------------------------------------------------------- code: brackets on blue
d, b = tile("#6cb8ff", "#1f4fe0")
ICONS["code"] = ("<defs>" + d + lg("br", (0, "#ffffff"), (1, "#dce8ff")) + "</defs>" + b
    + '<g filter="url(#IDsh)" fill="none" stroke="url(#IDbr)" stroke-width="7" stroke-linecap="round" stroke-linejoin="round">'
    '<path d="M36 31 19 50l17 19M64 31l17 19-17 19M55 25 45 75"/></g>')

# ---------------------------------------------------------------- camera
d, b = tile("#6e737b", "#24262a", glow_a=".2")
ICONS["camera"] = ("<defs>" + d
    + lg("bd", (0, "#3c3f45"), (1, "#141518"))
    + lg("rm", (0, "#b9bec6"), (1, "#4a4e55"))
    + rg("le", .38, .32, .75, (0, "#a597ff"), (.45, "#3a2d9a"), (1, "#0c0a24"))
    + "</defs>" + b
    + '<g filter="url(#IDsh)"><path d="M38 26h24l4 7H38z" fill="#2a2c30"/>'
    '<rect x="13" y="31" width="74" height="47" rx="9" fill="url(#IDbd)"/>'
    '<rect x="13" y="31" width="74" height="47" rx="9" fill="none" stroke="#fff" stroke-opacity=".14" stroke-width=".8"/></g>'
    '<circle cx="50" cy="54.5" r="17" fill="url(#IDrm)"/>'
    '<circle cx="50" cy="54.5" r="13.5" fill="#0b0b0e"/>'
    '<circle cx="50" cy="54.5" r="11" fill="url(#IDle)"/>'
    '<ellipse cx="45.5" cy="49.5" rx="4" ry="2.6" fill="#fff" opacity=".7" transform="rotate(-30 45.5 49.5)"/>'
    '<circle cx="77" cy="40" r="2.6" fill="#ffb02e"/>')

# ---------------------------------------------------------------- video: a play button on a screen
d, b = tile("#3a3a40", "#111113", glow_a=".18")
ICONS["video"] = ("<defs>" + d + lg("sc", (0, "#ff9a4d"), (1, "#ff2e63"), x2=1) + "</defs>" + b
    + '<g filter="url(#IDsh)"><rect x="14" y="24" width="72" height="50" rx="9" fill="url(#IDsc)"/>'
    '<rect x="14" y="24" width="72" height="50" rx="9" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width=".8"/></g>'
    '<path d="M44 37.5v23a2 2 0 0 0 3 1.7l19-11.5a2 2 0 0 0 0-3.4L47 35.8a2 2 0 0 0-3 1.7z" fill="#fff" filter="url(#IDsl)"/>')

# ---------------------------------------------------------------- maps
d, b = tile("#eaf6dc", "#c8e6b0")
ICONS["maps"] = ("<defs>" + d
    + lg("wt", (0, "#a9dcff"), (1, "#6bbcf5"))
    + lg("pin", (0, "#ff6a5c"), (1, "#e3261b"))
    + "</defs>" + b
    + '<path d="M60 0h40v48C86 46 72 37 67 25 63 16 61 8 60 0z" fill="url(#IDwt)"/>'
    '<path d="M0 72c18-4 30 2 40 12 6 6 8 12 9 16H0z" fill="#a6d98a"/>'
    '<path d="M-4 62C30 55 58 64 104 44" fill="none" stroke="#fff" stroke-width="9"/>'
    '<path d="M-4 62C30 55 58 64 104 44" fill="none" stroke="#ffd24a" stroke-width="5"/>'
    '<path d="M24 104 44 0" fill="none" stroke="#fff" stroke-width="6"/>'
    '<g filter="url(#IDsh)"><path d="M58 18a14 14 0 0 1 14 14c0 10.5-14 25-14 25S44 42.5 44 32a14 14 0 0 1 14-14z" fill="url(#IDpin)"/>'
    '<circle cx="58" cy="32" r="5.2" fill="#fff"/></g>')

# ---------------------------------------------------------------- store: a shopping bag
d, b = tile("#5ec0ff", "#1160ee")
ICONS["store"] = ("<defs>" + d + lg("bg2", (0, "#ffffff"), (1, "#dfeaff")) + "</defs>" + b
    + '<g filter="url(#IDsh)"><path d="M38 40v-8a12 12 0 0 1 24 0v8" fill="none" stroke="#fff" stroke-width="4.5" stroke-linecap="round"/>'
    '<path d="M25 38h50l-3.4 36a6 6 0 0 1-6 5.4H34.4a6 6 0 0 1-6-5.4z" fill="url(#IDbg2)"/>'
    '<circle cx="38" cy="47" r="2.6" fill="#2f7bf0"/><circle cx="62" cy="47" r="2.6" fill="#2f7bf0"/></g>')

# ---------------------------------------------------------------- ai: a sparkle
d, b = tile("#a35bff", "#3110b8")
ICONS["ai"] = ("<defs>" + d + rg("gw", .5, .5, .5, (0, "#fff", ".55"), (1, "#fff", "0"))
    + lg("sk", (0, "#ffffff"), (1, "#e6dcff")) + "</defs>" + b
    + '<circle cx="44" cy="54" r="30" fill="url(#IDgw)"/>'
    '<g filter="url(#IDsh)" fill="url(#IDsk)"><path d="M44 22c2.5 14 8 21.5 22 24-14 2.5-19.5 10-22 24-2.5-14-8-21.5-22-24 14-2.5 19.5-10 22-24z"/>'
    '<path d="M72 18c1.2 6.5 3.8 9.5 10 10.8-6.2 1.3-8.8 4.3-10 10.8-1.2-6.5-3.8-9.5-10-10.8 6.2-1.3 8.8-4.3 10-10.8z"/></g>')

# ---------------------------------------------------------------- game: a controller
d, b = tile("#ff7ccd", "#6a3bff")
ICONS["game"] = ("<defs>" + d + lg("pad", (0, "#ffffff"), (1, "#e7e2f7")) + "</defs>" + b
    + '<g filter="url(#IDsh)"><path d="M29 34h42c9.5 0 15.5 9 16.5 22 .9 11-3 18-9 18-5 0-7.5-4-10.5-8.5-1.5-2.3-3.5-3.5-6-3.5H38c-2.5 0-4.5 1.2-6 3.5C29 70 26.5 74 21.5 74c-6 0-9.9-7-9-18C13.5 43 19.5 34 29 34z" fill="url(#IDpad)"/>'
    '<path d="M27 47v12M21 53h12" stroke="#6a3bff" stroke-width="4" stroke-linecap="round"/>'
    '<circle cx="66" cy="49" r="3.4" fill="#ff4fa8"/><circle cx="74" cy="56" r="3.4" fill="#3d9bff"/></g>')

# ---------------------------------------------------------------- wallet: cards in a pocket
d, b = tile("#38383d", "#0d0d0f", glow_a=".15")
cards = [("#ffbf1f", 18), ("#2fc76a", 28), ("#ff6a3d", 38), ("#3a8bff", 48)]
ICONS["wallet"] = ("<defs>" + d + lg("pk", (0, "#2a2a2e"), (1, "#111113")) + "</defs>" + b
    + '<g filter="url(#IDsh)">'
    + "".join(f'<rect x="16" y="{y}" width="68" height="24" rx="4" fill="{c}"/><path d="M20 {y+0.7}h60" stroke="#fff" stroke-opacity=".45" stroke-width=".8"/>' for c, y in cards)
    + '<path d="M14 58h22c4 0 6 6 14 6s10-6 14-6h22v18a6 6 0 0 1-6 6H20a6 6 0 0 1-6-6z" fill="url(#IDpk)"/>'
    '<path d="M14 58h22c4 0 6 6 14 6s10-6 14-6h22" fill="none" stroke="#fff" stroke-opacity=".18" stroke-width=".8"/></g>')

# ---------------------------------------------------------------- device: a phone
d, b = tile("#f2f4f7", "#c2c8d0")
ICONS["device"] = ("<defs>" + d
    + lg("fr", (0, "#5a5e66"), (1, "#1d1f23"))
    + lg("sc", (0, "#5ac8fa"), (1, "#5856d6"), x2=1)
    + "</defs>" + b
    + '<g filter="url(#IDsh)"><rect x="32" y="12" width="36" height="76" rx="9" fill="url(#IDfr)"/>'
    '<rect x="34.5" y="14.5" width="31" height="71" rx="7" fill="url(#IDsc)"/>'
    '<rect x="44" y="17.5" width="12" height="3.6" rx="1.8" fill="#0d0e10"/>'
    '<path d="M36 20c8-3 20-3 28 6" fill="none" stroke="#fff" stroke-opacity=".3" stroke-width="1"/></g>')

ORDER = ["files", "browser", "mail", "chat", "music", "photos", "calendar", "notes", "settings",
         "terminal", "code", "camera", "video", "maps", "store", "ai", "game", "wallet", "device"]
assert set(ORDER) == set(ICONS), set(ORDER) ^ set(ICONS)
for k, v in ICONS.items():
    assert '"##' not in v, k

HEAD = '''//! The built-in icons, drawn as small illustrations in the idiom of a
//! desktop app icon: a tile of its own colour with a soft light from above,
//! and a subject built in a few lit layers, bright along its top edges and
//! sitting on a short shadow, the way current macOS icons are drawn.
//! All are kaviri's own artwork; none is any vendor's icon.
//!
//! Each is the inside of a 100 unit tile. The caller clips it to a shape
//! (a squircle on macOS, a rounded square elsewhere), supplies `IDsh`, a
//! soft drop shadow for the subject, and `IDsl`, a tight contact shadow,
//! and replaces `ID` with a prefix unique to the page so gradients never
//! collide.
//!
//! Generated by `scripts/icons.py`; edit that and run it rather than
//! editing the strings here.

pub const ART: &[(&str, &str)] = &[
'''
TAIL = '''];

/// Icons drawn as a bare shape rather than on a tile: the caller skips the tile's clip
/// and rim and draws them to fill the canvas, the way the system draws a folder.
pub const BARE: &[&str] = &["files"];

pub fn art(name: &str) -> Option<&'static str> {
    ART.iter().find(|a| a.0 == name).map(|a| a.1)
}
'''
out = HEAD + "".join(f'    (\n        "{k}",\n        r##"{ICONS[k]}"##,\n    ),\n' for k in ORDER) + TAIL
open(sys.argv[1], "w").write(out)
print("wrote", len(ORDER), "icons")
