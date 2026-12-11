//! Agent-facing control protocol: newline-delimited JSON ops.
//!
//! Every executed op auto-emits a timestamped mark (on the recording clock)
//! carrying the target element's bounding box in CSS pixels; the zoom
//! generator consumes these.

use crate::backdrop::Choice;
use crate::cdp::Cdp;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

pub struct Mark {
    pub t: f64,
    pub kind: String,
    pub label: String,
    /// CSS-pixel viewport box (x, y, w, h) of the interaction target.
    pub bbox: Option<(f64, f64, f64, f64)>,
    /// The surface the target sits on: the card, panel or form around it.
    ///
    /// A control is almost never the thing a viewer is reading. The Track button is at the
    /// right edge of a card, so a crop centred on the button cuts the left of the card off,
    /// and the shot is of a button with no idea what it belongs to. When this box is present
    /// and it fits, the camera frames it instead of the target.
    pub context: Option<(f64, f64, f64, f64)>,
}

/// Where an interaction lands, in CSS pixels: the point the mouse event goes
/// to, the target's box if it has one (the zoom generator's input), and the
/// pointer shape the OS would show over it.
struct Aim {
    point: (f64, f64),
    bbox: Option<(f64, f64, f64, f64)>,
    /// The surface the target sits on, if there is a sensible one. See Mark::context.
    context: Option<(f64, f64, f64, f64)>,
    cursor: String,
}

pub struct Session {
    pub cdp: Cdp,
    pub marks: Vec<Mark>,
    pub css_w: u32,
    pub css_h: u32,
    pub scale: f64,
    /// The video's size. Independent of the viewport, so a phone-shaped take can still
    /// be a 1080p file.
    pub out_size: (u32, u32),
    pub out_path: Option<String>,
    pub keep_temp: bool,
    pub cursor: CursorCfg,
    /// Backdrop for the finished video; resolved at render time.
    pub background: Choice,
    /// The device the take is framed as being filmed on, if any.
    pub frame: Option<crate::device::Spec>,
    /// Whether the frame was settled before launch (by `--frame`, or by a
    /// `frame` op read ahead of time in record mode), so the op is a no-op.
    pub frame_fixed: bool,
    /// Whether the viewport and the backdrop were chosen on the command line,
    /// which a `frame` op then leaves alone.
    pub sized: bool,
    pub background_fixed: bool,
    /// Whether a slow capture is motion interpolated up to the output frame rate.
    pub smooth: crate::zoom::Smooth,
    /// Seconds of the tail dissolved into the opening so the take loops without a cut.
    pub loop_tail: f64,
    pub rendered: Option<(f64, usize)>,
    /// Where the page last saw the mouse, so a hover glides from there instead of teleporting.
    pub pointer: Option<(f64, f64)>,
    /// Narration, voiceover, music, loudness and captions; see `crate::soundtrack`.
    pub sound: crate::soundtrack::Cfg,
    /// The take's `say` and `voice` clips, on the recording clock.
    pub clips: Vec<crate::soundtrack::Clip>,
    /// When the speech in flight ends, on the recording clock. A `wait` stretches to it.
    pub speech_until: f64,
    /// The speech engine, chosen the first time a line is said.
    /// Speech engines made so far, by name: `--tts`, and any a line's voice names.
    engines: std::collections::HashMap<String, std::sync::Arc<dyn crate::tts::Engine>>,
    /// Title cards and callouts for the take; see `crate::motion`.
    pub cards: Vec<crate::motion::Card>,
    /// The browser binary asked for, so the cards can be rendered in a browser of their own.
    chromium: Option<String>,
}

/// The pointer shapes kaviri can draw, in the macOS idiom.
pub const CURSOR_SHAPES: &[(&str, &str)] = &[
    (
        "arrow",
        "the classic pointer; the fallback for anything else",
    ),
    ("hand", "pointing hand, for links and buttons"),
    ("text", "I-beam, for text fields and editable content"),
    (
        "touch",
        "a phone's tap indicator: a soft dot shown only around a touch (phone frames' default)",
    ),
];

/// A 1x pointer is a 24 CSS px arrow, which is a speck once a 1470px take is
/// scaled into a phone-sized player. Just under 2x reads clearly without
/// covering the thing it is pointing at.
pub const DEFAULT_CURSOR_SCALE: f64 = 1.75;

/// Which pointer to draw, and how big.
#[derive(Clone, Copy)]
pub struct CursorCfg {
    /// `None` follows whatever is under the pointer; `Some` pins one shape.
    pub shape: Option<&'static str>,
    /// Multiplier over a 1x system pointer.
    pub scale: f64,
    pub enabled: bool,
    /// How it looks and moves: "classic" or "soft". See CURSOR_STYLES.
    pub style: &'static str,
}

/// The looks the pointer comes in.
pub const CURSOR_STYLES: &[(&str, &str)] = &[
    (
        "classic",
        "the macOS pointer, eased between points, with a blue ring on a click",
    ),
    (
        "soft",
        "a rounded pointer on a spring glide that leans into its motion and presses in on a click (default)",
    ),
];

/// Where the text is being entered, in CSS pixels, as [x, y, height].
///
/// kaviri records agents, not people. There is no hand on a mouse to follow, and the pointer it
/// draws is a prop: it is parked wherever the field was clicked and stays there while a whole
/// sentence is typed. The thing that actually moves, and the thing a viewer is reading, is the
/// caret. So that is what the camera follows.
///
/// Works for contenteditable through the selection, and for input and textarea by mirroring the
/// text up to the caret into a hidden element with the same typography and measuring where it
/// ends. Returns null when there is nothing focused to measure.
const CARET_JS: &str = r#"(() => {
  const el = document.activeElement;
  if (!el) return null;
  if (el.isContentEditable) {
    const s = getSelection();
    if (s && s.rangeCount) {
      const r = s.getRangeAt(0).getBoundingClientRect();
      if (r.height) return [r.left, r.top, r.height];
    }
    const r = el.getBoundingClientRect();
    return [r.left, r.top, r.height];
  }
  if (el.value === undefined) return null;
  const r = el.getBoundingClientRect(), cs = getComputedStyle(el);
  const d = document.createElement('div');
  for (const k of ['fontFamily','fontSize','fontWeight','fontStyle','letterSpacing',
                   'textTransform','paddingLeft','paddingTop','borderLeftWidth','borderTopWidth',
                   'width','lineHeight','textIndent'])
    d.style[k] = cs[k];
  d.style.position = 'absolute';
  d.style.left = '-9999px';
  d.style.top = '0';
  d.style.visibility = 'hidden';
  d.style.whiteSpace = el.tagName === 'TEXTAREA' ? 'pre-wrap' : 'pre';
  d.style.wordWrap = 'break-word';
  const upto = el.selectionEnd == null ? el.value.length : el.selectionEnd;
  d.textContent = el.value.slice(0, upto);
  const tip = document.createElement('span');
  tip.textContent = '\u200b';
  d.appendChild(tip);
  document.body.appendChild(d);
  const ox = tip.offsetLeft, oy = tip.offsetTop;
  d.remove();
  const lh = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.2 || 16;
  return [r.left + ox - (el.scrollLeft || 0), r.top + oy - (el.scrollTop || 0), lh];
})()"#;

/// Spacing of the synthetic pan samples laid down across a typing op, in seconds. Close enough
/// that the movement reads as continuous, far enough apart not to bloat the filter expression.
const CARET_SAMPLE_S: f64 = 0.12;

impl Default for CursorCfg {
    fn default() -> CursorCfg {
        CursorCfg {
            shape: None,
            scale: DEFAULT_CURSOR_SCALE,
            enabled: true,
            style: "soft",
        }
    }
}

/// The `--cursor` values, for help and error text.
pub fn cursor_help() -> String {
    let mut s = CURSOR_SHAPES
        .iter()
        .map(|(n, d)| format!("  {n:<10} {d}"))
        .collect::<Vec<_>>()
        .join("\n");
    s.push_str("\n  auto       follow the element under the pointer (default)");
    s.push_str("\n  none       draw no pointer at all");
    s
}

impl CursorCfg {
    pub fn parse(name: &str, scale: f64) -> Result<CursorCfg, String> {
        if !(scale.is_finite() && (0.2..=8.0).contains(&scale)) {
            return Err("--cursor-scale must be between 0.2 and 8".into());
        }
        match name {
            "none" | "off" => Ok(CursorCfg {
                shape: None,
                scale,
                enabled: false,
                style: "soft",
            }),
            "auto" => Ok(CursorCfg {
                shape: None,
                scale,
                enabled: true,
                style: "soft",
            }),
            n => match CURSOR_SHAPES.iter().find(|(s, _)| *s == n) {
                Some((s, _)) => Ok(CursorCfg {
                    shape: Some(s),
                    scale,
                    enabled: true,
                    style: "soft",
                }),
                None => Err(format!(
                    "unknown cursor: {n}\n\nCursors:\n{}",
                    cursor_help()
                )),
            },
        }
    }
}

impl CursorCfg {
    /// Set the look, by name from CURSOR_STYLES.
    pub fn with_style(mut self, name: &str) -> Result<CursorCfg, String> {
        match CURSOR_STYLES.iter().find(|(s, _)| *s == name) {
            Some((s, _)) => {
                self.style = s;
                Ok(self)
            }
            None => Err(format!(
                "unknown cursor style: {name}\n\nCursor styles:\n{}",
                CURSOR_STYLES
                    .iter()
                    .map(|(n, d)| format!("  {n:<10} {d}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            )),
        }
    }
}

/// Classify an element the way the OS would: what shape should be over it.
/// Shared by the selector and point paths, and deliberately independent of the
/// injected overlay so it still answers when the cursor is turned off.
const KIND_FN: &str = "((el) => { const cs = getComputedStyle(el).cursor, \
    tag = el.tagName.toLowerCase(); \
  if (cs === 'pointer' || cs === 'grab' || cs === 'grabbing') return 'hand'; \
  if (cs === 'text' || cs === 'vertical-text') return 'text'; \
  if (tag === 'textarea' || el.isContentEditable) return 'text'; \
  if (tag === 'input') return /^(button|submit|reset|checkbox|radio|range|color|file|image)$/ \
    .test(el.type || 'text') ? 'hand' : 'text'; \
  if (tag === 'a' || tag === 'button' || tag === 'select' || \
      el.getAttribute('role') === 'button') return 'hand'; \
  return 'arrow'; })";

/// Injected into every document: a large macOS-style cursor + click ripple, so
/// the video shows pointer intent (headless capture has no OS cursor).
///
/// Drawn as vector SVG at the requested size rather than an upscaled bitmap, so
/// it stays crisp when a zoom crops into it. It lives in the page, which means
/// it is captured as part of the frame and the zoom transform carries it along
/// for free: no second compositing path, no chance of the pointer and the
/// content disagreeing about where the click happened.
///
/// Each shape is painted twice over the same geometry, a thick white pass and
/// then the black body, so a shape built from several overlapping pieces (the
/// hand) gets one clean outline around the union rather than seams between the
/// pieces.
const CURSOR_JS: &str = r##"
(() => {
  const S = __KAVIRI_SCALE__;
  const PIN = __KAVIRI_SHAPE__;
  /* soft: the pointer screen-recording apps draw. A rounded arrowhead with no tail, moved by a
     spring rather than a fixed-length CSS ease, so a long move and a short one both arrive the
     way a hand does, with a lean in the direction of travel and a press on each click. */
  const SOFT = __KAVIRI_STYLE__ === 'soft';
  const SHAPES = {
    soft: {
      w: 17, h: 21, vb: '-2.5 -2.5 17 21', ox: 2.5, oy: 2.5, fill: 1, hw: 3.6, bw: 0,
      parts: '<path d="M0.6 0.9C0.6 0.4 1.1 0.1 1.5 0.4L11.4 9.6C11.8 10 11.5 10.7 11 10.7' +
        'L5.6 10.9C5.3 10.9 5.1 11 4.9 11.2L1.6 15.3C1.2 15.8 0.6 15.5 0.6 15Z"/>'
    },
    arrow: {
      w: 16, h: 24, vb: '-2 -2 16 24', ox: 2, oy: 2, fill: 1, hw: 3, bw: 0,
      parts: '<path d="M0 0L0 16.8L4.2 12.9L6.3 19.4L9.1 19.7L7 13.25L9.8 13.6Z"/>'
    },
    hand: {
      /* An index finger, three shorter knuckles, a thumb and a fist, drawn as
         overlapping rounded rects: the two-pass paint turns their union into one
         outlined silhouette, so the pieces never show as seams. */
      w: 22, h: 27, vb: '-2 -1 22 27', ox: 8, oy: 2, fill: 1, hw: 3, bw: 0,
      parts:
        '<rect x="4" y="1" width="4" height="13" rx="2"/>' +
        '<rect x="7.6" y="8.5" width="3.8" height="6" rx="1.9"/>' +
        '<rect x="11" y="9.6" width="3.7" height="5.4" rx="1.85"/>' +
        '<rect x="14.3" y="10.9" width="3.4" height="4.9" rx="1.7"/>' +
        '<rect x="0.3" y="13.5" width="4" height="7" rx="2"/>' +
        '<rect x="2.6" y="12.8" width="15.1" height="10.2" rx="4.5"/>'
    },
    text: {
      w: 12, h: 24, vb: '-6 -12 12 24', ox: 6, oy: 12, fill: 0, hw: 4.2, bw: 1.7,
      parts: '<path d="M-3.2 -8.8H3.2M0 -8.8V8.8M-3.2 8.8H3.2"/>'
    },
    /* What iOS and Android draw for "show touches": a soft grey disc under the
       finger, there only while the finger is. No outline pass, no shadow. */
    touch: {
      w: 24, h: 24, vb: '-12 -12 24 24', ox: 12, oy: 12, raw:
        '<circle r="10.5" fill="rgba(128,128,128,.42)" stroke="rgba(255,255,255,.75)" stroke-width="1.2"/>'
    }
  };
  /* A frame can pin a shape after launch (serve mode's frame op), so the pin
     is read at every paint rather than fixed at install. */
  const pinned = () => window.__kaviri_force_shape || PIN;
  const svg = (s) => s.raw ?
    '<svg xmlns="http://www.w3.org/2000/svg" width="' + (s.w * S) + '" height="' +
    (s.h * S) + '" viewBox="' + s.vb +
    '" style="position:absolute;left:0;top:0;display:block;overflow:visible">' + s.raw + '</svg>' :
    '<svg xmlns="http://www.w3.org/2000/svg" width="' + (s.w * S) + '" height="' +
    (s.h * S) + '" viewBox="' + s.vb +
    '" style="position:absolute;left:0;top:0;display:block;overflow:visible">' +
    '<g fill="' + (s.fill ? '#fff' : 'none') + '" stroke="#fff" stroke-width="' + s.hw +
    '" stroke-linejoin="round" stroke-linecap="round">' + s.parts + '</g>' +
    '<g fill="' + (s.fill ? '#0b0b0c' : 'none') + '" stroke="' +
    (s.bw ? '#0b0b0c' : 'none') + '" stroke-width="' + s.bw +
    '" stroke-linejoin="round" stroke-linecap="round">' + s.parts + '</g></svg>';
  const state = { k: null, x: -400, y: -400 };
  const ensure = () => {
    let c = document.getElementById('__kaviri_cursor');
    if (c) return c;
    c = document.createElement('div');
    c.id = '__kaviri_cursor';
    /* Zero-sized box: the SVG hangs off its top-left, so one translate puts the
       hot spot of any shape exactly on the point being clicked. */
    c.style.cssText = 'position:fixed;left:0;top:0;width:0;height:0;' +
      'z-index:2147483647;pointer-events:none;' +
      (SOFT ? 'transform-origin:0 0;' : '') +
      'transform:translate(-400px,-400px);will-change:transform;' +
      'filter:drop-shadow(0 ' + (1.2 * S) + 'px ' + (1.8 * S) + 'px rgba(0,0,0,.38))';
    (document.body || document.documentElement).appendChild(c);
    return c;
  };
  const apply = (k) => {
    const c = ensure();
    k = pinned() || k || state.k || 'arrow';
    /* One pointer for links and plain surfaces alike: the soft look is about a calm, steady
       shape, and a hand popping in at every button works against it. The I-beam stays, since
       it tells a viewer typing is about to start. */
    if (SOFT && (k === 'arrow' || k === 'hand')) k = 'soft';
    if (!SHAPES[k]) k = 'arrow';
    if (k !== state.k) {
      state.k = k;
      c.innerHTML = svg(SHAPES[k]);
      c.style.filter = k === 'touch' ? 'none' :
        'drop-shadow(0 ' + (1.2 * S) + 'px ' + (1.8 * S) + 'px rgba(0,0,0,.38))';
    }
    const s = SHAPES[k];
    if (SOFT && k !== 'touch') {
      place(state.x, state.y);
    } else {
      c.style.transform =
        'translate(' + (state.x - s.ox * S) + 'px,' + (state.y - s.oy * S) + 'px)';
    }
    /* A finger is on the glass only around a touch: show the dot, then lift. */
    if (k === 'touch') {
      c.style.transition = 'opacity .18s ease-out';
      c.style.opacity = '1';
      clearTimeout(state.lift);
      state.lift = setTimeout(() => { c.style.opacity = '0'; }, 700);
    } else {
      /* No CSS glide on position: the pointer is drawn exactly where the real mouse is, and
         kaviri moves the real mouse along the path, so the hover a viewer sees happens under
         the tip they see. */
      c.style.transition = 'none';
      c.style.opacity = '1';
    }
  };
  /* The soft pointer's motion. Position is not animated here at all: it is wherever the real
     mouse last was, set from the trusted mousemove itself (below), so the page's hover and the
     drawn tip change in the same task and therefore in the same painted frame. kaviri glides
     the real mouse along an eased path, which is where the softness of the move comes from.
     What is animated is the look: a lean that follows horizontal speed, and a stiff spring on
     scale for the click press. Runs on requestAnimationFrame only while something is moving,
     and steps in 4 ms slices so a long frame under capture cannot make it unstable. It reads
     the page clock, so --slowmo slows it with everything else. */
  const sp = { x: null, y: null, vx: 0, lt: null, r: 0, p: 1, pv: 0, pt: 1, run: false,
               t: null };
  const KS = 900, DS = 2 * Math.sqrt(KS) * 0.62;
  const draw = () => {
    if (sp.x === null) return;
    const c = ensure(), s = SHAPES[state.k] || SHAPES.soft;
    c.style.transform = 'translate(' + sp.x + 'px,' + sp.y + 'px) rotate(' + sp.r +
      'deg) scale(' + sp.p + ') translate(' + (-s.ox * S) + 'px,' + (-s.oy * S) + 'px)';
  };
  const frame = (t) => {
    let dt = sp.t === null ? 1 / 60 : Math.min(0.06, Math.max(0, (t - sp.t) / 1000));
    sp.t = t;
    /* Speed is measured from the placements; once they stop coming the pointer has stopped. */
    if (sp.lt === null || performance.now() - sp.lt > 60) sp.vx *= Math.exp(-dt * 14);
    while (dt > 0) {
      const h = Math.min(dt, 0.004);
      dt -= h;
      const lean = Math.max(-11, Math.min(11, sp.vx * 0.011));
      sp.r += (lean - sp.r) * Math.min(1, h * 16);
      sp.pv += (KS * (sp.pt - sp.p) - DS * sp.pv) * h;
      sp.p += sp.pv * h;
    }
    const still = Math.abs(sp.vx) < 0.5 && Math.abs(sp.r) < 0.05 &&
      sp.pt === 1 && Math.abs(sp.p - 1) < 0.002 && Math.abs(sp.pv) < 0.05;
    if (still) {
      sp.vx = sp.r = sp.pv = 0; sp.p = 1;
      sp.run = false; sp.t = null;
    }
    draw();
    if (sp.run) requestAnimationFrame(frame);
  };
  const kick = () => {
    if (sp.x === null) return;
    if (!sp.run) { sp.run = true; requestAnimationFrame(frame); }
  };
  const place = (x, y) => {
    const now = performance.now();
    if (x === sp.x && y === sp.y) { draw(); return; }
    /* The first placement, or one coming back from off-screen, lands without a lean. */
    if (sp.x === null || sp.x < -100 || x < -100) {
      sp.vx = 0;
    } else if (sp.lt !== null && now - sp.lt > 4) {
      /* Placements a few ms apart are one position reported twice (the event, then kaviri's
         own call, which can differ by a rounding), not a burst of speed. */
      const v = (x - sp.x) / ((now - sp.lt) / 1000);
      sp.vx += (v - sp.vx) * 0.5;
    }
    sp.x = x; sp.y = y; sp.lt = now;
    draw();
    kick();
  };
  let lastPress = -1e9;
  window.__kaviri = {
    move(x, y, k) { state.x = x; state.y = y; apply(k); },
    shape(k) { apply(k); },
    /* `late` is kaviri's own call after it pressed the mouse: it draws the press only if the
       page never saw the mousedown (an iframe took it), so a press is never drawn twice. */
    ripple(x, y, late) {
      const now = performance.now();
      if (late && now - lastPress < 150) return;
      lastPress = now;
      if (state.k === 'touch') { apply('touch'); return; }
      if (SOFT) {
        /* The press shows on the frame of the click: start part way in, then spring. */
        sp.pt = 0.8; sp.p = Math.min(sp.p, 0.9); sp.pv = Math.min(sp.pv, 0); draw(); kick();
        setTimeout(() => { sp.pt = 1; kick(); }, 120);
        if (!document.getElementById('__kaviri_style_soft')) {
          const st = document.createElement('style'); st.id = '__kaviri_style_soft';
          st.textContent = '@keyframes __kaviri_s{from{transform:scale(.25);opacity:.95}' +
            'to{transform:scale(1.5);opacity:0}}';
          (document.head || document.documentElement).appendChild(st);
        }
        const R = 15 * Math.max(1, S * 0.85);
        const d = document.createElement('div');
        d.style.cssText = 'position:fixed;left:' + (x - R) + 'px;top:' + (y - R) + 'px;' +
          'width:' + (2 * R) + 'px;height:' + (2 * R) + 'px;border-radius:50%;' +
          'background:radial-gradient(circle,rgba(20,20,26,.34) 0,rgba(20,20,26,.22) 60%,rgba(20,20,26,0) 72%);' +
          'box-shadow:inset 0 0 0 ' + Math.max(1.5, S) + 'px rgba(255,255,255,.6);' +
          'z-index:2147483646;pointer-events:none;' +
          'animation:__kaviri_s .55s cubic-bezier(.2,.7,.3,1) forwards';
        (document.body || document.documentElement).appendChild(d);
        setTimeout(() => d.remove(), 650);
        return;
      }
      if (!document.getElementById('__kaviri_style')) {
        const s = document.createElement('style'); s.id = '__kaviri_style';
        s.textContent = '@keyframes __kaviri_r{from{transform:scale(.4);opacity:1}' +
          'to{transform:scale(1.7);opacity:0}}';
        (document.head || document.documentElement).appendChild(s);
      }
      const R = 18 * Math.max(1, S * 0.85);
      const r = document.createElement('div');
      r.style.cssText = 'position:fixed;left:' + (x - R) + 'px;top:' + (y - R) + 'px;' +
        'width:' + (2 * R) + 'px;height:' + (2 * R) + 'px;border-radius:50%;' +
        'border:' + Math.max(3, 1.7 * S) + 'px solid rgba(59,130,246,.85);' +
        'z-index:2147483646;pointer-events:none;' +
        'animation:__kaviri_r .5s ease-out forwards';
      (document.body || document.documentElement).appendChild(r);
      setTimeout(() => r.remove(), 600);
    }
  };
  /* The drawn pointer follows the real one, from inside the event that moved it. Capture phase
     on window, registered before any page script, so it runs before the page's own handlers
     and nothing the page does can stop it. Only trusted events (kaviri's input, not a page's
     synthetic ones), and only in the top document: a frame's copy of this script must not
     draw a second pointer inside the frame. A tap indicator is not moved by the mouse; it
     appears where kaviri taps. */
  if (window.top === window) {
    addEventListener('mousemove', (e) => {
      if (!e.isTrusted || (pinned() || state.k) === 'touch') return;
      window.__kaviri.move(e.clientX, e.clientY);
    }, true);
    addEventListener('mousedown', (e) => {
      if (!e.isTrusted || e.button !== 0) return;
      window.__kaviri.ripple(e.clientX, e.clientY);
    }, true);
  }
})();
"##;

/// Slows the page's own clock by `__KAVIRI_SLOWMO__`, installed before any page script runs.
///
/// A browser under software rendering paints a canvas-heavy page six to twelve times a
/// second, however fast the capture is. Running the page's time slower gives it k times as
/// long to paint each moment, and the frames are stamped in page time, so the video comes out
/// at normal speed with k times the real frames. Nothing is interpolated.
///
/// Everything a page reads time from is warped around one origin, so they stay consistent
/// with each other: performance.now, the requestAnimationFrame timestamp, Date.now, and the
/// timer delays. CSS animations and transitions are slowed separately through the CDP
/// Animation domain. `new Date()` is left alone: a page drawing from it is rare, and
/// replacing the Date constructor breaks more pages than it helps.
const SLOWMO_JS: &str = r##"
(() => {
  const K = __KAVIRI_SLOWMO__;
  if (!(K > 1) || window.__kaviri_slowmo) return;
  window.__kaviri_slowmo = K;
  const pn = performance.now.bind(performance);
  const p0 = pn();
  const warp = (t) => p0 + (t - p0) / K;
  performance.now = () => warp(pn());
  const dn = Date.now;
  const d0 = dn();
  Date.now = () => d0 + (dn() - d0) / K;
  const raf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (cb) => raf((t) => cb(warp(t)));
  const st = window.setTimeout.bind(window);
  const si = window.setInterval.bind(window);
  window.setTimeout = (f, ms, ...a) => st(f, (+ms || 0) * K, ...a);
  window.setInterval = (f, ms, ...a) => si(f, (+ms || 0) * K, ...a);
})();
"##;

/// How long the pointer takes to travel to a click or a field, in page time.
const SETTLE_MS: u64 = 500;

/// Ease in and out, so the pointer leaves and arrives the way a hand does. A hover's path.
fn smoothstep(f: f64) -> f64 {
    let f = f.clamp(0.0, 1.0);
    f * f * (3.0 - 2.0 * f)
}

/// The travel to a click: the step response of the spring the soft pointer used to run in
/// the page (stiffness 190, damping ratio 0.86), so it leaves quickly and eases a long way in,
/// scaled so that it lands exactly on the target at the end of the move rather than
/// approaching it for ever. It overshoots by under a pixel in a thousand.
fn settle(f: f64) -> f64 {
    const T: f64 = SETTLE_MS as f64 / 1000.0;
    let s = |t: f64| {
        let w = 190f64.sqrt();
        let z: f64 = 0.86;
        let wd = w * (1.0 - z * z).sqrt();
        1.0 - (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin())
    };
    let f = f.clamp(0.0, 1.0);
    s(f * T) / s(T)
}

fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

/// Read a millisecond duration field off an op.
///
/// `as_u64` on its own answers `None` for every JSON number that is not a
/// non-negative integer, and the op then silently ran with its default: a
/// generator that emits `"timeout_ms": 180000.0` got twenty seconds, and
/// `"typewriter_ms": 62.5` typed at eighteen. Any finite, non-negative number is
/// honoured; anything else is a named error rather than a quiet fallback.
fn duration_ms(op: &Value, field: &str, default: u64) -> Result<u64, String> {
    match op.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => match v.as_f64() {
            Some(n) if n.is_finite() && n >= 0.0 => Ok(n.round() as u64),
            _ => Err(format!(
                "{field} must be a non-negative number of milliseconds, got {v}"
            )),
        },
    }
}

/// One key as `Input.dispatchKeyEvent` wants it: the DOM `key` and `code`, the Windows virtual
/// key code that Chromium still routes some handlers by, and the text a printable key inserts.
#[derive(Debug, Clone, PartialEq)]
struct KeyDef {
    key: String,
    code: String,
    vk: i64,
    text: Option<String>,
}

/// CDP's modifier bits, the order a chord is written in, and the key each one is.
const MODIFIERS: [(&str, i64, &str, i64); 4] = [
    ("Alt", 1, "AltLeft", 18),
    ("Control", 2, "ControlLeft", 17),
    ("Meta", 4, "MetaLeft", 91),
    ("Shift", 8, "ShiftLeft", 16),
];

/// Punctuation on a US layout: unshifted, shifted, code, virtual key.
const PUNCT: [(char, char, &str, i64); 11] = [
    ('-', '_', "Minus", 189),
    ('=', '+', "Equal", 187),
    ('[', '{', "BracketLeft", 219),
    (']', '}', "BracketRight", 221),
    ('\\', '|', "Backslash", 220),
    (';', ':', "Semicolon", 186),
    ('\'', '"', "Quote", 222),
    (',', '<', "Comma", 188),
    ('.', '>', "Period", 190),
    ('/', '?', "Slash", 191),
    ('`', '~', "Backquote", 192),
];
const SHIFTED_DIGITS: &str = ")!@#$%^&*(";

fn modifier_name(s: &str) -> Option<&'static str> {
    Some(match s.to_ascii_lowercase().as_str() {
        "alt" | "option" | "opt" => "Alt",
        "control" | "ctrl" => "Control",
        "meta" | "cmd" | "command" | "super" => "Meta",
        "shift" => "Shift",
        _ => return None,
    })
}

/// A single key by name or by the character it types. Returns the definition and whether
/// typing it needs Shift held (a capital letter, `?`, `!`), so `"?"` behaves like the real key.
fn key_def(name: &str) -> Result<(KeyDef, bool), String> {
    let named = |key: &str, code: &str, vk: i64, text: Option<&str>| KeyDef {
        key: key.into(),
        code: code.into(),
        vk,
        text: text.map(|t| t.into()),
    };
    let lower = name.to_ascii_lowercase();
    let def = match lower.as_str() {
        "enter" | "return" => named("Enter", "Enter", 13, Some("\r")),
        "tab" => named("Tab", "Tab", 9, None),
        "escape" | "esc" => named("Escape", "Escape", 27, None),
        "backspace" => named("Backspace", "Backspace", 8, None),
        "delete" | "del" => named("Delete", "Delete", 46, None),
        "space" => named(" ", "Space", 32, Some(" ")),
        "arrowup" | "up" => named("ArrowUp", "ArrowUp", 38, None),
        "arrowdown" | "down" => named("ArrowDown", "ArrowDown", 40, None),
        "arrowleft" | "left" => named("ArrowLeft", "ArrowLeft", 37, None),
        "arrowright" | "right" => named("ArrowRight", "ArrowRight", 39, None),
        "home" => named("Home", "Home", 36, None),
        "end" => named("End", "End", 35, None),
        "pageup" => named("PageUp", "PageUp", 33, None),
        "pagedown" => named("PageDown", "PageDown", 34, None),
        "insert" => named("Insert", "Insert", 45, None),
        _ => {
            if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<i64>().ok()) {
                if (1..=24).contains(&n) {
                    let k = format!("F{n}");
                    return Ok((named(&k, &k, 111 + n, None), false));
                }
            }
            if let Some(m) = modifier_name(name) {
                let (_, _, code, vk) = MODIFIERS.iter().find(|m2| m2.0 == m).unwrap();
                return Ok((named(m, code, *vk, None), false));
            }
            let mut chars = name.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else {
                return Err(format!(
                    "press: unknown key {name:?}; use a single character or a name such as \
                     Enter, Tab, Escape, ArrowDown, PageDown, Space, F5"
                ));
            };
            let t = c.to_string();
            if c.is_ascii_alphabetic() {
                let up = c.to_ascii_uppercase();
                let def = named(&t, &format!("Key{up}"), up as i64, Some(&t));
                return Ok((def, c.is_ascii_uppercase()));
            }
            if c.is_ascii_digit() {
                return Ok((named(&t, &format!("Digit{c}"), c as i64, Some(&t)), false));
            }
            if let Some(i) = SHIFTED_DIGITS.find(c) {
                let def = named(&t, &format!("Digit{i}"), 48 + i as i64, Some(&t));
                return Ok((def, true));
            }
            if c == ' ' {
                return Ok((named(" ", "Space", 32, Some(" ")), false));
            }
            if let Some(&(a, b, code, vk)) = PUNCT.iter().find(|p| p.0 == c || p.1 == c) {
                return Ok((named(&t, code, vk, Some(&t)), c == b && c != a));
            }
            return Err(format!(
                "press: {name:?} is not on a US keyboard; use type for text that is not"
            ));
        }
    };
    Ok((def, false))
}

/// `"Meta+Shift+K"` into the modifiers to hold, in order, and the key to press under them.
/// A literal plus is written as the last part: `"+"`, `"Shift++"`.
fn parse_chord(chord: &str) -> Result<(Vec<&'static str>, KeyDef), String> {
    if chord.is_empty() {
        return Err("press needs key, such as \"Enter\" or \"Meta+L\"".into());
    }
    let (head, last) = if chord == "+" {
        ("", "+")
    } else if let Some(h) = chord.strip_suffix("++") {
        (h, "+")
    } else {
        match chord.rsplit_once('+') {
            Some((h, l)) => (h, l),
            None => ("", chord),
        }
    };
    let mut mods: Vec<&'static str> = Vec::new();
    if !head.is_empty() {
        for part in head.split('+') {
            let m = modifier_name(part.trim()).ok_or_else(|| {
                format!(
                    "press: {part:?} in {chord:?} is not a modifier (Shift, Control, Alt, Meta)"
                )
            })?;
            if !mods.contains(&m) {
                mods.push(m);
            }
        }
    }
    let (mut def, needs_shift) = key_def(last.trim())?;
    // A capital letter alone means Shift, the way a person types one. In a chord it is just
    // how shortcuts are written: `Meta+L` is Command-L, not Command-Shift-L, so the letter is
    // sent as the lowercase key it is unless the chord names Shift itself.
    let letter_in_chord = !mods.is_empty() && def.code.starts_with("Key");
    if letter_in_chord && !mods.contains(&"Shift") {
        def.key = def.key.to_ascii_lowercase();
        def.text = def.text.map(|t| t.to_ascii_lowercase());
    } else if needs_shift && !mods.contains(&"Shift") {
        mods.push("Shift");
    }
    Ok((mods, def))
}

/// Synthesise every line of a script before the browser starts, so a missing voice or a bad
/// key fails in a second rather than halfway through a take, and the take itself finds each
/// line already in the cache. Checks that every `voice` clip, the voiceover and the music
/// exist, too. Returns how many lines there were.
pub fn prepare_lines(cfg: &crate::soundtrack::Cfg, ops: &[Value]) -> Result<usize, String> {
    for (f, flag) in [(&cfg.voiceover, "--voiceover"), (&cfg.music, "--music")] {
        if let Some(f) = f {
            if !f.is_file() {
                return Err(format!("{flag}: no file at {}", f.display()));
            }
        }
    }
    for op in ops.iter().filter(|o| o["op"] == "voice") {
        let f = op["file"].as_str().unwrap_or("");
        if !Path::new(f).is_file() {
            return Err(format!("voice: no clip at {f:?}"));
        }
    }
    let lines: Vec<&Value> = ops.iter().filter(|o| o["op"] == "say").collect();
    if lines.is_empty() {
        return Ok(0);
    }
    let mut made = std::collections::HashMap::new();
    for (i, op) in lines.iter().enumerate() {
        let text = op["text"]
            .as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| format!("say {} has no text", i + 1))?;
        let spec = op["voice"].as_str().or(cfg.voice.as_deref());
        let (e, voice) = crate::tts::resolve(&cfg.tts, spec, &mut made, &crate::tts::env_lookup)
            .map_err(|err| format!("say {}: {err}", i + 1))?;
        crate::tts::speak(&*e, text, &voice)?;
    }
    let mut names: Vec<&str> = made.values().map(|e| e.name()).collect();
    names.sort_unstable();
    eprintln!(
        "kaviri: {} line(s) of narration ready ({})",
        lines.len(),
        names.join(", ")
    );
    Ok(lines.len())
}

impl Session {
    #[allow(clippy::too_many_arguments)]
    pub fn launch(
        chromium: Option<&str>,
        css_w: u32,
        css_h: u32,
        scale: f64,
        out_size: (u32, u32),
        keep_temp: bool,
        cursor: CursorCfg,
        audio: bool,
        extensions: &[std::path::PathBuf],
    ) -> Result<Session, String> {
        let mut cdp = Cdp::launch(chromium, css_w, css_h, scale, audio, extensions)?;
        if audio {
            // The binding first: the tap looks for it when it installs, and stays out of the
            // page entirely if it is missing.
            cdp.send(
                "Runtime.addBinding",
                json!({ "name": crate::audio::BINDING }),
            )?;
            cdp.send(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({ "source": crate::audio::AUDIO_JS }),
            )?;
            cdp.audio = Some(crate::audio::AudioTrack::new());
        }
        // `--keep-temp` is about every intermediate the run produces, and the frame
        // spool is by far the largest of them.
        cdp.set_keep_spool(keep_temp);
        if cursor.enabled {
            let source = CURSOR_JS
                .replace("__KAVIRI_SCALE__", &format!("{:.4}", cursor.scale))
                .replace("__KAVIRI_SHAPE__", &js_string(cursor.shape.unwrap_or("")))
                .replace("__KAVIRI_STYLE__", &js_string(cursor.style));
            cdp.send(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({ "source": source }),
            )?;
        }
        Ok(Session {
            cdp,
            marks: Vec::new(),
            css_w,
            css_h,
            scale,
            out_size,
            out_path: None,
            keep_temp,
            cursor,
            background: Choice::Auto,
            frame: None,
            frame_fixed: false,
            sized: false,
            background_fixed: false,
            smooth: crate::zoom::Smooth::Auto,
            loop_tail: 0.0,
            rendered: None,
            pointer: None,
            sound: crate::soundtrack::Cfg::default(),
            clips: Vec::new(),
            speech_until: f64::NEG_INFINITY,
            engines: std::collections::HashMap::new(),
            cards: Vec::new(),
            chromium: chromium.map(String::from),
        })
    }

    /// Run `f` on its own thread while the frame pump keeps going, so a second of speech
    /// synthesis is not a second of frozen video.
    fn pumping<T: Send + 'static>(
        &mut self,
        f: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let h = std::thread::spawn(f);
        while !h.is_finished() {
            self.cdp.sleep_pump(25)?;
        }
        h.join()
            .map_err(|_| "the speech thread panicked".to_string())?
    }

    /// The text, voice and engine of a `say`. The voice is the line's own, else `--voice`, and
    /// may name its engine ("elevenlabs:<id>"); the engine is otherwise `--tts`.
    #[allow(clippy::type_complexity)]
    fn line_of(
        &mut self,
        op: &Value,
    ) -> Result<(String, String, std::sync::Arc<dyn crate::tts::Engine>), String> {
        let text = op["text"]
            .as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or("say needs text: what to say")?
            .to_string();
        let spec = op["voice"]
            .as_str()
            .map(String::from)
            .or_else(|| self.sound.voice.clone());
        let (e, voice) = crate::tts::resolve(
            &self.sound.tts,
            spec.as_deref(),
            &mut self.engines,
            &crate::tts::env_lookup,
        )?;
        Ok((text, voice, e))
    }

    /// Put a clip on the take's clock at this moment, and wait it out if the op asks.
    fn place(
        &mut self,
        kind: &str,
        op: &Value,
        speech: crate::tts::Speech,
        text: Option<String>,
    ) -> Result<Value, String> {
        let gain_db = match op.get("gain_db") {
            None | Some(Value::Null) => 0.0,
            Some(v) => v
                .as_f64()
                .filter(|g| g.is_finite() && (-60.0..=24.0).contains(g))
                .ok_or_else(|| {
                    format!("{kind} gain_db must be a number from -60 to 24, got {v}")
                })?,
        };
        let secs = speech.secs;
        let timed = speech.timed;
        let label = text
            .clone()
            .unwrap_or_else(|| op["file"].as_str().unwrap_or("").to_string());
        let mut m = self.mark(kind, &label, None);
        let at = self.cdp.now_rec();
        if self.cdp.is_recording() {
            self.clips.push(crate::soundtrack::Clip {
                at,
                speech,
                gain_db,
                text,
            });
            self.speech_until = self.speech_until.max(at + secs);
        }
        m["secs"] = json!((secs * 1000.0).round() / 1000.0);
        m["until"] = json!(((at + secs) * 1000.0).round() / 1000.0);
        m["timed_words"] = json!(timed);
        if op["wait"].as_bool() == Some(true) {
            let pad = duration_ms(op, "pad_ms", 150)?;
            self.cdp.sleep_pump((secs * 1000.0).ceil() as u64 + pad)?;
        }
        Ok(m)
    }

    /// Frame the take as a device. A phone frame also makes the browser claim
    /// to be that phone, so the site serves the layout the frame shows.
    pub fn set_frame(&mut self, spec: Option<crate::device::Spec>) -> Result<(), String> {
        let ua = spec.as_ref().and_then(|s| s.os.user_agent());
        self.cdp.send(
            "Emulation.setDeviceMetricsOverride",
            json!({"width": self.css_w, "height": self.css_h,
                   "deviceScaleFactor": self.scale, "mobile": ua.is_some()}),
        )?;
        if let Some(ua) = ua {
            self.cdp
                .send("Emulation.setUserAgentOverride", json!({ "userAgent": ua }))?;
        }
        /*
         * A phone has no pointer. Unless a shape was chosen, a phone frame
         * draws the tap indicator, on this page and every page after it.
         */
        if self.cursor.enabled && self.cursor.shape.is_none() {
            let pin = if ua.is_some() { "'touch'" } else { "''" };
            let src = format!("window.__kaviri_force_shape = {pin};");
            self.cdp.send(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({ "source": src }),
            )?;
            let _ = self.cdp.evaluate(&src);
        }
        self.frame = spec;
        Ok(())
    }

    /// Change the viewport, scale and video size mid-session, for a `frame`
    /// op in serve mode. The browser window is resized too: the compositor
    /// surface is the window, and a viewport taller than it would be
    /// captured cropped.
    fn resize(&mut self, css: (u32, u32), scale: f64, out: (u32, u32)) -> Result<(), String> {
        let (dw, dh) = (
            (css.0 as f64 * scale).round() as u32,
            (css.1 as f64 * scale).round() as u32,
        );
        if let Ok(w) = self.cdp.send("Browser.getWindowForTarget", json!({})) {
            if let Some(id) = w["windowId"].as_i64() {
                let _ = self.cdp.send(
                    "Browser.setWindowBounds",
                    json!({"windowId": id, "bounds": {"width": dw, "height": dh}}),
                );
            }
        }
        self.css_w = css.0;
        self.css_h = css.1;
        self.scale = scale;
        self.out_size = out;
        Ok(())
    }

    /// Draw the frame's chrome for this take. Decoration, so a failure costs
    /// the frame and never the take.
    fn framing(&mut self) -> Option<crate::zoom::Framing> {
        let spec = self.frame.clone()?;
        let out_w = self.out_size.0 - self.out_size.0 % 2;
        let out_h = self.out_size.1 - self.out_size.1 % 2;
        /*
         * The camera zooms the whole composite, so it is drawn at twice the
         * video's size where that stays a sane number of pixels: a 1.85x zoom
         * then samples real detail instead of upscaling. Past 4800 on a side
         * the plate and the zoom pass cost more than the sharpness is worth.
         */
        let ss: u32 = if out_w * 2 <= 4800 && out_h * 2 <= 4800 {
            2
        } else {
            1
        };
        let (out_w, out_h) = (out_w * ss, out_h * ss);
        let page = self
            .cdp
            .evaluate_within(crate::device::PAGE_JS, std::time::Duration::from_secs(5))
            .map(|v| crate::device::PageInfo::from_value(&v))
            .unwrap_or_else(|e| {
                eprintln!("kaviri: could not read the page for its frame ({e}); drawing it blank");
                crate::device::PageInfo {
                    top_bg: "#ffffff".into(),
                    bottom_bg: "#ffffff".into(),
                    ..Default::default()
                }
            });
        let wallpaper = crate::backdrop::background(spec.os.wallpaper())
            .unwrap_or(&crate::backdrop::BACKGROUNDS[0]);
        let mut page = page;
        page.wall_dark =
            crate::backdrop::top_lightness(&self.background, wallpaper, 0.04).map(|l| l < 0.55);
        let g = crate::device::geometry(&spec, out_w, out_h, self.css_w, self.css_h);
        let html = crate::device::html(&spec, &page, &g);
        if crate::env::is_set("DEBUG") {
            let _ = std::fs::write(crate::cdp::session_dir().ok()?.join("frame.html"), &html);
        }
        match self.cdp.render_html_png(&html, out_w, out_h) {
            Ok(png) => Some(crate::zoom::Framing {
                ss,
                layout: g.layout(),
                chrome_png: png,
                wallpaper,
                name: spec.os.name(),
            }),
            Err(e) => {
                eprintln!("kaviri: frame unavailable ({e}); rendering without it");
                None
            }
        }
    }

    /// Where the caret sits horizontally, in CSS pixels, or None if nothing is focused.
    fn caret_x(&mut self) -> Option<f64> {
        self.cdp.evaluate(CARET_JS).ok().and_then(|v| {
            v.as_array()
                .and_then(|a| a.first().and_then(|x| x.as_f64()))
        })
    }

    /// Run the page's clock `k` times slower than real time; see `SLOWMO_JS`. Called once,
    /// before the first navigate, so the warp is in place before any page script runs.
    pub fn set_slowmo(&mut self, k: f64) -> Result<(), String> {
        self.cdp.slowmo = k;
        if let Some(track) = self.cdp.audio.as_mut() {
            track.set_slowmo(k);
        }
        if k > 1.0 {
            self.cdp.send(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({ "source": SLOWMO_JS.replace("__KAVIRI_SLOWMO__", &format!("{k:.4}")) }),
            )?;
        }
        Ok(())
    }

    /// CSS animations and transitions run on the document timeline, which the JS warp
    /// cannot reach. Each new document starts at rate 1, so this follows every navigate.
    fn slow_css(&mut self) -> Result<(), String> {
        if self.cdp.slowmo > 1.0 {
            self.cdp.send("Animation.enable", json!({}))?;
            self.cdp.send(
                "Animation.setPlaybackRate",
                json!({ "playbackRate": 1.0 / self.cdp.slowmo }),
            )?;
        }
        Ok(())
    }

    fn mark(&mut self, kind: &str, label: &str, bbox: Option<(f64, f64, f64, f64)>) -> Value {
        self.mark_in(kind, label, bbox, None)
    }

    fn mark_in(
        &mut self,
        kind: &str,
        label: &str,
        bbox: Option<(f64, f64, f64, f64)>,
        context: Option<(f64, f64, f64, f64)>,
    ) -> Value {
        let t = self.cdp.now_rec();
        if self.cdp.is_recording() {
            self.marks.push(Mark {
                t,
                kind: kind.to_string(),
                label: label.to_string(),
                bbox,
                context,
            });
        }
        json!({
            "event": "mark", "t": t, "kind": kind, "label": label,
            "box": bbox.map(|(x, y, w, h)| vec![x, y, w, h]),
            "recording": self.cdp.is_recording(),
        })
    }

    /// Scroll element into view, settle, and describe where the interaction
    /// lands: the point, the target's box (CSS px), and the pointer shape that
    /// belongs over it.
    fn resolve_box(&mut self, selector: &str) -> Result<Aim, String> {
        let sel = js_string(selector);
        let js = format!(
            "(() => {{ const el = document.querySelector({sel}); if (!el) return null; \
             el.scrollIntoView({{block:'center', inline:'center', behavior:'instant'}}); \
             return true; }})()"
        );
        let found = self.cdp.evaluate(&js)?;
        if found.is_null() {
            return Err(format!("selector not found: {selector}"));
        }
        self.cdp.sleep_pump(120)?; // let layout/scroll settle
                                   // Ask for the visibility facts in the same round trip as the geometry. A
                                   // node that matched the selector is not necessarily a thing that can be
                                   // clicked: a zero-size or hidden element has a box of all zeros, and
                                   // dispatching to its centre is a real click on whatever sits in the
                                   // viewport's top-left corner, reported as a success.
        let js = format!(
            "(() => {{ const el = document.querySelector({sel}); if (!el) return null; \
             const r = el.getBoundingClientRect(), cs = getComputedStyle(el); \
             const cx = r.x + r.width / 2, cy = r.y + r.height / 2; \
             let top = null; \
             if (r.width > 0 && r.height > 0 && cx >= 0 && cy >= 0 && \
                 cx < innerWidth && cy < innerHeight) {{ \
               const t = document.elementFromPoint(cx, cy); \
               if (t && t !== el && !el.contains(t) && !t.contains(el)) \
                 top = t.tagName.toLowerCase() + (t.id ? '#' + t.id : ''); \
             }} \
             let ctx = null; \
             for (let p = el.parentElement, hops = 0; p && hops < 8; p = p.parentElement, hops++) {{ \
               const pr = p.getBoundingClientRect(), pcs = getComputedStyle(p); \
               if (pr.width < r.width * 1.05 || pr.height < r.height * 1.5) continue; \
               if (pr.width > innerWidth * 0.98 && pr.height > innerHeight * 0.98) break; \
               const painted = (pcs.backgroundColor && \
                     pcs.backgroundColor !== 'rgba(0, 0, 0, 0)' && \
                     pcs.backgroundColor !== 'transparent') || \
                   parseFloat(pcs.borderTopWidth) > 0 || \
                   (pcs.boxShadow && pcs.boxShadow !== 'none'); \
               if (painted || p.tagName === 'FORM') {{ \
                 ctx = [pr.x, pr.y, pr.width, pr.height]; break; \
               }} \
             }} \
             return [r.x, r.y, r.width, r.height, {KIND_FN}(el), \
                     r.width * r.height > 0, \
                     cs.visibility !== 'hidden' && cs.display !== 'none', top, ctx]; }})()"
        );
        let v = self.cdp.evaluate(&js)?;
        let a = v
            .as_array()
            .ok_or_else(|| format!("selector vanished: {selector}"))?;
        let num = |i: usize| a.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0);
        let b = (num(0), num(1), num(2), num(3));
        if a.get(6).and_then(|x| x.as_bool()) != Some(true) {
            return Err(format!(
                "selector matched a non-visible element (display:none or visibility:hidden): {selector}"
            ));
        }
        if a.get(5).and_then(|x| x.as_bool()) != Some(true) {
            return Err(format!(
                "selector matched a zero-size element, so there is no point to aim at: {selector}"
            ));
        }
        if let Some(top) = a.get(7).and_then(|x| x.as_str()) {
            return Err(format!(
                "selector {selector} is covered by <{top}> at its centre point; \
                 close the overlay, or target the element that is actually on top"
            ));
        }
        /*
         * The surface the control sits on, when the page has one. Walked up from the target
         * rather than guessed: the first ancestor that is painted (a background, a border, a
         * shadow) or is a form, and is taller than the target rather than merely wider.
         *
         * Height is the discriminating axis and width barely is. A card is only slightly wider
         * than the field inside it, so an early version requiring 1.4x the width found nothing
         * for a text input and the typing shots stayed cropped; the same card is three or four
         * times the height of its field. Eight hops stops a deeply nested control walking all
         * the way to <body>, which is not a card and would frame nothing.
         */
        let context = a.get(8).and_then(|c| c.as_array()).and_then(|c| {
            let n = |i: usize| c.get(i).and_then(|x| x.as_f64());
            Some((n(0)?, n(1)?, n(2)?, n(3)?))
        });

        Ok(Aim {
            point: (b.0 + b.2 / 2.0, b.1 + b.3 / 2.0),
            bbox: Some(b),
            context,
            cursor: a
                .get(4)
                .and_then(|k| k.as_str())
                .unwrap_or("arrow")
                .to_string(),
        })
    }

    /// The pointer shape for a bare x/y click: whatever is under that point.
    fn kind_at(&mut self, x: f64, y: f64) -> String {
        let js = format!(
            "(() => {{ const el = document.elementFromPoint({x:.1},{y:.1}); \
             return el ? {KIND_FN}(el) : 'arrow'; }})()"
        );
        self.cdp
            .evaluate(&js)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "arrow".into())
    }

    /// Glide the pointer to a point, in the shape that belongs there.
    ///
    /// The real mouse travels the whole way, not just the drawn one: the page sees every step,
    /// so a hover on anything the pointer crosses (the target included) fires when the drawn
    /// tip gets there, not all at once when the click lands. The settle always happens, cursor
    /// or no cursor: the pause before a click is part of the pacing the zoom is cut against.
    fn cursor_to(&mut self, x: f64, y: f64, kind: &str) -> Result<(), String> {
        if self.touch() {
            // A finger does not travel to a tap: the dot appears where it lands.
            if self.cursor.enabled {
                let k = js_string(kind);
                let js = format!("window.__kaviri && __kaviri.move({x:.1},{y:.1},{k})");
                let _ = self.cdp.evaluate(&js);
            }
            return self.cdp.sleep_pump(SETTLE_MS);
        }
        self.mouse_glide(x, y, kind, SETTLE_MS, settle)
    }

    /// Whether the pointer is a phone's tap indicator rather than a mouse pointer.
    fn touch(&self) -> bool {
        match self.cursor.shape {
            Some(s) => s == "touch",
            None => self
                .frame
                .as_ref()
                .and_then(|f| f.os.user_agent())
                .is_some(),
        }
    }

    fn mouse_click(&mut self, x: f64, y: f64) -> Result<(), String> {
        /*
         * The press is drawn by the page's own mousedown handler (CURSOR_JS), in the same task
         * as the page's reaction to it, so both land on one frame. The call after is only for
         * a press the top document never saw, such as one inside an iframe.
         */
        for (t, clicks) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 1)] {
            self.cdp.send(
                "Input.dispatchMouseEvent",
                json!({"type": t, "x": x, "y": y, "button": "left", "clickCount": clicks}),
            )?;
        }
        if self.cursor.enabled {
            let js = format!("window.__kaviri && __kaviri.ripple({x:.1},{y:.1},true)");
            let _ = self.cdp.evaluate(&js);
        }
        self.pointer = Some((x, y));
        Ok(())
    }

    /// Move the real mouse along a path, not just to its end, and the drawn one with it.
    ///
    /// A single mouseMoved at the target fires `:hover` but hands a pointermove handler one
    /// sample, so anything that tracks the pointer (a tilt, eyes that follow it, a parallax)
    /// jumps once and sits still. Stepping the path every frame or so gives those handlers the
    /// motion a hand would.
    ///
    /// The drawn cursor is not animated on its own. It used to be, by a spring in the page
    /// chasing these steps, and a spring chasing a moving point trails it: at the speed of a
    /// 700ms hover the page lit a row up while the drawn tip was still 80 to 220 CSS px short
    /// of it. Now the page places the drawn cursor from inside the mousemove this sends, so the
    /// hover and the tip move in the same task and are painted in the same frame, and `ease`
    /// is the only thing shaping the motion.
    fn mouse_glide(
        &mut self,
        x: f64,
        y: f64,
        kind: &str,
        ms: u64,
        ease: fn(f64) -> f64,
    ) -> Result<(), String> {
        // About a frame at 60fps, in page time: the drawn cursor moves only when this does.
        const STEP_MS: u64 = 16;
        let (x0, y0) = self.pointer.unwrap_or((x, y));
        let still = (x - x0).abs() < 0.05 && (y - y0).abs() < 0.05;
        /*
         * Paced by the clock, not by a step count. Under capture every pump can block on a
         * screenshot, and a 2x screenshot takes longer than a step, so twenty steps of 33ms
         * stretched a 700ms hover to several seconds. Reading the position off elapsed time
         * keeps the move as long as it was asked to be, however few samples fit in it.
         */
        let started = std::time::Instant::now();
        loop {
            // In page time, like `ms`, so a glide under --slowmo lasts as long in the video.
            let elapsed = (started.elapsed().as_secs_f64() * 1000.0 / self.cdp.slowmo) as u64;
            let f = if ms == 0 || still {
                1.0
            } else {
                (elapsed as f64 / ms as f64).min(1.0)
            };
            let e = ease(f);
            let (px, py) = (x0 + (x - x0) * e, y0 + (y - y0) * e);
            self.cdp.send(
                "Input.dispatchMouseEvent",
                json!({"type": "mouseMoved", "x": px, "y": py, "button": "none"}),
            )?;
            if self.cursor.enabled {
                // Sets the shape, and places the pointer if the mousemove never reached the
                // top document (an iframe under the pointer takes it).
                let js = format!(
                    "window.__kaviri && __kaviri.move({px:.2},{py:.2},{})",
                    js_string(kind)
                );
                let _ = self.cdp.evaluate(&js);
            }
            if f >= 1.0 {
                break;
            }
            self.cdp
                .sleep_pump(STEP_MS.min(ms - elapsed.min(ms)).max(1))?;
        }
        self.pointer = Some((x, y));
        // A pointer already on its mark still takes the time the move was given.
        if still && ms > 0 {
            self.cdp.sleep_pump(ms)?;
        }
        Ok(())
    }

    fn click_target(&mut self, op: &Value) -> Result<Aim, String> {
        if let Some(sel) = op["selector"].as_str() {
            self.resolve_box(sel)
        } else {
            let x = op["x"].as_f64().ok_or("click needs selector or x/y")?;
            let y = op["y"].as_f64().ok_or("click needs selector or x/y")?;
            Ok(Aim {
                point: (x, y),
                bbox: Some((x - 10.0, y - 10.0, 20.0, 20.0)),
                // A bare point has no element, so there is nothing to find a surface from.
                context: None,
                cursor: self.kind_at(x, y),
            })
        }
    }

    /// A `click` or `hover` inside an extension popup. The drawn pointer moves over the
    /// popup's mirror in the page, the camera frames it like any click, and the real event
    /// goes to the popup's own page, so whatever it does happens for real.
    fn popup_pointer(&mut self, op: &Value, click: bool) -> Result<Value, String> {
        let what = if click { "click" } else { "hover" };
        let sel = op["selector"]
            .as_str()
            .ok_or_else(|| format!("{what} in a popup needs a selector"))?;
        let rect = self
            .cdp
            .refresh_popup(true)?
            .ok_or_else(|| format!("{what}: no popup is open; send {{\"op\":\"popup\"}} first"))?;
        let b = self.cdp.popup_eval(&crate::popup::box_js(sel))?;
        let Some(b) = b.as_array().filter(|a| a.len() == 4) else {
            return Err(format!("{what}: no visible {sel} in the popup"));
        };
        let f = |i: usize| b[i].as_f64().unwrap_or(0.0);
        let (bx, by, bw, bh) = (f(0), f(1), f(2), f(3));
        let (cx, cy) = (bx + bw / 2.0, by + bh / 2.0);
        let (px, py) = (rect.0 + cx, rect.1 + cy);
        let bbox = (rect.0 + bx, rect.1 + by, bw, bh);
        let label = format!("popup {sel}");
        let m = if click {
            self.cursor_to(px, py, "hand")?;
            let m = self.mark_in("click", &label, Some(bbox), Some(rect));
            self.cdp.popup_mouse("mouseMoved", cx, cy)?;
            self.cdp.popup_mouse("mousePressed", cx, cy)?;
            self.cdp.popup_mouse("mouseReleased", cx, cy)?;
            m
        } else {
            let ms = duration_ms(op, "ms", 500)?;
            let m = self.mark_in("hover", &label, Some(bbox), Some(rect));
            self.mouse_glide(px, py, "hand", ms, smoothstep)?;
            self.cdp.popup_mouse("mouseMoved", cx, cy)?;
            m
        };
        self.cdp.refresh_popup(true)?;
        self.cdp.sleep_pump(if click { 250 } else { 150 })?;
        Ok(m)
    }

    /// Execute one op; returns the mark/result JSON to report to the agent.
    pub fn exec(&mut self, op: &Value) -> Result<Value, String> {
        let kind = op["op"].as_str().ok_or("missing \"op\" field")?.to_string();
        match kind.as_str() {
            "navigate" => {
                let url_in = op["url"].as_str().ok_or("navigate needs url")?;
                self.cdp.reclaim_window()?;
                // Bare paths become file:// URLs.
                let url = if url_in.contains("://") || url_in.starts_with("about:") {
                    url_in.to_string()
                } else {
                    let p = std::fs::canonicalize(url_in)
                        .map_err(|e| format!("cannot resolve path {url_in}: {e}"))?;
                    format!("file://{}", p.display())
                };
                let budget = duration_ms(op, "timeout_ms", 25_000)?;
                self.cdp.clear_events();
                let r = self.cdp.send("Page.navigate", json!({"url": url}))?;
                if let Some(err) = r["errorText"].as_str() {
                    // ERR_ABORTED is what Chromium reports when the navigation turned
                    // into a download or was superseded by another one. The page is
                    // fine and the take carries on; everything else is a Chrome error
                    // page, which is not what the script asked to film.
                    if err != "net::ERR_ABORTED" {
                        return Err(format!("navigate failed: {err}: {url}"));
                    }
                }
                let loaded = self
                    .cdp
                    .wait_event("Page.loadEventFired", Duration::from_millis(budget))?;
                if !loaded {
                    // A same-document navigation (a hash change, a pushState route)
                    // never fires load because the document never changed. That is a
                    // success; a document still parsing after the whole budget is not.
                    let state = self.cdp.evaluate("document.readyState")?;
                    if state.as_str() != Some("complete") {
                        return Err(format!(
                            "navigate: no load event after {:.1}s and the document is still \
                             \"{}\": {url}\n  \
                             raise it with {{\"op\":\"navigate\",\"url\":\"...\",\"timeout_ms\":60000}}",
                            budget as f64 / 1000.0,
                            state.as_str().unwrap_or("unknown")
                        ));
                    }
                }
                self.slow_css()?;
                self.cdp.sleep_pump(350)?;
                Ok(self.mark("navigate", &url, None))
            }
            "click" if op["popup"].as_bool() == Some(true) => self.popup_pointer(op, true),
            "hover" if op["popup"].as_bool() == Some(true) => self.popup_pointer(op, false),
            "popup" => {
                if op["close"].as_bool() == Some(true) {
                    self.cdp.close_popup()?;
                    self.cdp.sleep_pump(150)?;
                    return Ok(self.mark("popup", "closed", None));
                }
                let ext = crate::popup::pick(&self.cdp.extensions, op["extension"].as_str())?;
                let page = ext.popup.clone().ok_or_else(|| {
                    format!(
                        "popup: {} has no popup (no action.default_popup in its manifest)",
                        ext.name
                    )
                })?;
                let url = format!("chrome-extension://{}/{page}", ext.id);
                let rect = self.cdp.open_popup(&url)?;
                self.cdp.sleep_pump(duration_ms(op, "ms", 400)?)?;
                let controls = self.cdp.popup_eval(crate::popup::CONTROLS_JS)?;
                let mut m = self.mark("popup", &ext.name, Some(rect));
                m["url"] = json!(url);
                m["controls"] = controls;
                Ok(m)
            }
            "click" => {
                let aim = self.click_target(op)?;
                let (x, y) = aim.point;
                self.cursor_to(x, y, &aim.cursor)?;
                let m = self.mark_in(
                    "click",
                    op["selector"].as_str().unwrap_or("point"),
                    aim.bbox,
                    aim.context,
                );
                self.mouse_click(x, y)?;
                self.cdp.sleep_pump(250)?;
                Ok(m)
            }
            "hover" => {
                let mut aim = self.click_target(op)?;
                // `at` aims at a fraction of the element's box instead of its centre, so a
                // script can sweep a pointer across one element with a few hovers.
                if let Some(at) = op.get("at") {
                    let a = at.as_array().filter(|a| a.len() == 2);
                    let f = |i: usize| {
                        a.and_then(|a| a[i].as_f64())
                            .filter(|v| (0.0..=1.0).contains(v))
                    };
                    let (Some(fx), Some(fy)) = (f(0), f(1)) else {
                        return Err(format!(
                            "hover at must be [x, y] fractions of the box, each 0..1, got {at}"
                        ));
                    };
                    let (bx, by, bw, bh) = aim.bbox.ok_or("hover at needs a selector")?;
                    aim.point = (bx + bw * fx, by + bh * fy);
                }
                let (x, y) = aim.point;
                let ms = duration_ms(op, "ms", 500)?;
                let m = self.mark_in(
                    "hover",
                    op["selector"].as_str().unwrap_or("point"),
                    aim.bbox,
                    aim.context,
                );
                self.mouse_glide(x, y, &aim.cursor, ms, smoothstep)?;
                self.cdp.sleep_pump(150)?;
                Ok(m)
            }
            "type" => {
                let text = op["text"].as_str().ok_or("type needs text")?.to_string();
                // Fast by default. 45ms per character is a person hunting for keys; an agent
                // does not hunt, and a viewer does not want to watch one. A take can still ask
                // for slower with typewriter_ms when the point is to read along.
                let per_char = duration_ms(op, "typewriter_ms", 18)?;
                let mut context = None;
                let bbox = if let Some(sel) = op["selector"].as_str() {
                    let aim = self.resolve_box(sel)?;
                    let (x, y) = aim.point;
                    self.cursor_to(x, y, &aim.cursor)?;
                    self.mouse_click(x, y)?;
                    self.cdp.sleep_pump(150)?;
                    context = aim.context;
                    aim.bbox
                } else {
                    // Input.insertText delivers to whatever holds focus, and on a
                    // freshly navigated page that is <body>: the characters go
                    // nowhere, no box is recorded so the op earns no zoom, and the
                    // result JSON is indistinguishable from a take that worked.
                    let editable = self.cdp.evaluate(
                        "(() => { const el = document.activeElement; \
                          if (!el || el === document.body || el === document.documentElement) \
                            return false; \
                          if (el.isContentEditable) return true; \
                          const tag = el.tagName.toLowerCase(); \
                          if (tag === 'textarea') return true; \
                          if (tag === 'input') \
                            return !/^(button|submit|reset|checkbox|radio|range|color|file|image)$/ \
                              .test(el.type || 'text'); \
                          return false; })()",
                    )?;
                    if editable.as_bool() != Some(true) {
                        return Err("type without a selector needs a focused editable element; \
                             click one first, or pass a selector"
                            .into());
                    }
                    None
                };
                let sel = op["selector"].as_str().unwrap_or("").to_string();
                let m = self.mark_in("type", &sel, bbox, context);
                let field_h = bbox.map(|(_, _, _, h)| h).unwrap_or(24.0);
                let field_y = bbox.map(|(_, y, _, _)| y).unwrap_or(0.0);
                // Measure the caret either side of the typing, never during it. Asking the page
                // where the caret is costs a round trip, and doing that between keystrokes put
                // the round trip INSIDE the typing rhythm: the words came out slower than the
                // requested speed, and the camera moved in steps because the samples were as
                // uneven as the latency. Two measurements and an interpolation give a smooth
                // pan and typing that runs at the speed that was asked for.
                let t_start = self.cdp.now_rec();
                let caret_start = self.caret_x();
                for ch in text.chars() {
                    if ch == '\n' {
                        for t in ["rawKeyDown", "char", "keyUp"] {
                            self.cdp.send(
                                "Input.dispatchKeyEvent",
                                json!({"type": t, "key": "Enter", "code": "Enter",
                                       "text": "\r", "windowsVirtualKeyCode": 13}),
                            )?;
                        }
                    } else {
                        self.cdp
                            .send("Input.insertText", json!({"text": ch.to_string()}))?;
                    }
                    self.cdp.sleep_pump(per_char)?;
                }
                // Lay the pan down after the fact, evenly spaced across the time the typing
                // actually took. A caret is a line, not a box: it gets a sliver of width so the
                // framing has something to sit against, and the field's height so following it
                // does not tighten the zoom to one line of text.
                if self.cdp.is_recording() {
                    let t_end = self.cdp.now_rec();
                    if let (Some(x0), Some(x1)) = (caret_start, self.caret_x()) {
                        let span = t_end - t_start;
                        if span > 0.2 && (x1 - x0).abs() > 1.0 {
                            let steps = ((span / CARET_SAMPLE_S).round() as usize).clamp(2, 40);
                            for k in 1..=steps {
                                let f = k as f64 / steps as f64;
                                self.marks.push(Mark {
                                    t: t_start + span * f,
                                    kind: "type".into(),
                                    label: sel.clone(),
                                    bbox: Some((x0 + (x1 - x0) * f, field_y, 2.0, field_h)),
                                    // The caret's surface is the field's surface. Without this
                                    // the pan would frame the card and then drift off it as
                                    // soon as the caret marks took over.
                                    context,
                                });
                            }
                        }
                    }
                }
                Ok(m)
            }
            "press" => {
                let chord = op["key"]
                    .as_str()
                    .ok_or("press needs key, such as \"Enter\", \"ArrowDown\" or \"Meta+L\"")?
                    .to_string();
                let (mods, def) = parse_chord(&chord)?;
                let repeat = match op.get("repeat") {
                    None | Some(Value::Null) => 1,
                    Some(v) => match v.as_u64() {
                        Some(n) if (1..=200).contains(&n) => n,
                        _ => {
                            return Err(format!(
                                "press repeat must be a whole number 1..200, got {v}"
                            ))
                        }
                    },
                };
                let interval = duration_ms(op, "interval_ms", 120)?;
                let hold = duration_ms(op, "hold_ms", 0)?;
                if let Some(sel) = op["selector"].as_str() {
                    // Focus, not click: a click would move the pointer and earn a zoom, and a
                    // key press into a field should not look like a click on it.
                    let js = format!(
                        "(() => {{ const el = document.querySelector({}); if (!el) return false; \
                          el.focus(); return true; }})()",
                        js_string(sel)
                    );
                    if self.cdp.evaluate(&js)?.as_bool() != Some(true) {
                        return Err(format!("selector not found: {sel}"));
                    }
                }
                let bit = |m: &str| {
                    MODIFIERS
                        .iter()
                        .find(|x| x.0 == m)
                        .map(|x| x.1)
                        .unwrap_or(0)
                };
                let all: i64 = mods.iter().map(|m| bit(m)).sum();
                // A chord with Control or Meta is a shortcut, and a shortcut types nothing.
                let text = def.text.clone().filter(|_| all & (2 | 4) == 0);
                let m = self.mark("press", &chord, None);
                // Paced by the clock in page time, like a hover glide. Under capture every pump
                // can block on a screenshot, so sleeping the full interval after the keys were
                // sent made 120ms repeats land 230ms apart on a loaded machine.
                let page_ms = |t: std::time::Instant, slowmo: f64| {
                    (t.elapsed().as_secs_f64() * 1000.0 / slowmo) as u64
                };
                for i in 0..repeat {
                    let started = std::time::Instant::now();
                    let mut held = 0;
                    for name in &mods {
                        let (_, b, code, vk) = MODIFIERS.iter().find(|x| x.0 == *name).unwrap();
                        held |= b;
                        self.cdp.send(
                            "Input.dispatchKeyEvent",
                            json!({"type": "rawKeyDown", "key": name, "code": code,
                                   "windowsVirtualKeyCode": vk, "modifiers": held}),
                        )?;
                    }
                    let mut down = json!({
                        "type": if text.is_some() { "keyDown" } else { "rawKeyDown" },
                        "key": def.key, "code": def.code,
                        "windowsVirtualKeyCode": def.vk, "modifiers": all,
                    });
                    if let Some(t) = &text {
                        down["text"] = json!(t);
                        down["unmodifiedText"] = json!(t);
                    }
                    self.cdp.send("Input.dispatchKeyEvent", down)?;
                    let spent = page_ms(started, self.cdp.slowmo);
                    if hold > spent {
                        self.cdp.sleep_pump(hold - spent)?;
                    }
                    self.cdp.send(
                        "Input.dispatchKeyEvent",
                        json!({"type": "keyUp", "key": def.key, "code": def.code,
                               "windowsVirtualKeyCode": def.vk, "modifiers": all}),
                    )?;
                    for name in mods.iter().rev() {
                        let (_, b, code, vk) = MODIFIERS.iter().find(|x| x.0 == *name).unwrap();
                        held &= !b;
                        self.cdp.send(
                            "Input.dispatchKeyEvent",
                            json!({"type": "keyUp", "key": name, "code": code,
                                   "windowsVirtualKeyCode": vk, "modifiers": held}),
                        )?;
                    }
                    let spent = page_ms(started, self.cdp.slowmo);
                    if i + 1 < repeat && interval > spent {
                        self.cdp.sleep_pump(interval - spent)?;
                    }
                }
                self.cdp.sleep_pump(60)?;
                Ok(m)
            }
            "scroll" => {
                // No silent default here. `{"op":"scroll","top":600}` and a y that
                // arrived as the string "600" both used to scroll the page to the top
                // and report success, which looks exactly like a scroll that worked.
                let y = op["y"].as_f64().ok_or(
                    "scroll needs y: a number of CSS pixels, absolute from the top of the document",
                )?;
                if !y.is_finite() || y < 0.0 {
                    return Err(format!(
                        "scroll y must be a finite, non-negative number of CSS pixels, got {y}"
                    ));
                }
                let smooth = op["smooth"].as_bool().unwrap_or(true);
                let behavior = if smooth { "smooth" } else { "instant" };
                let js = format!("window.scrollTo({{top:{y},behavior:'{behavior}'}})");
                self.cdp.evaluate(&js)?;
                self.cdp.sleep_pump(if smooth { 800 } else { 120 })?;
                Ok(self.mark("scroll", &format!("y={y}"), None))
            }
            "wait" => {
                let has_ms = !op["ms"].is_null();
                let has_sel = !op["selector"].is_null();
                // Both fields together reads as "wait for this, but at most that
                // long", which is what timeout_ms is for. The old chain took the ms
                // branch and never looked at the selector, so the script raced ahead
                // of the page it meant to wait for.
                if has_ms && has_sel {
                    return Err("wait takes ms or selector, not both; \
                                use timeout_ms to bound a selector wait"
                        .into());
                }
                if op["speech"].as_bool() == Some(true) && !has_ms && !has_sel {
                    // Exactly to the end of what is being said.
                    let ms =
                        crate::soundtrack::stretch_ms(0, self.cdp.now_rec(), self.speech_until);
                    self.cdp.sleep_pump(ms)?;
                    return Ok(self.mark("wait", &format!("{ms}ms (speech)"), None));
                }
                if has_ms {
                    let asked = duration_ms(op, "ms", 0)?;
                    // A wait lasts until the line in flight is said, so the next action lands
                    // after the words that introduce it. "stretch": false opts out.
                    let ms = if op["stretch"].as_bool() == Some(false) {
                        asked
                    } else {
                        crate::soundtrack::stretch_ms(asked, self.cdp.now_rec(), self.speech_until)
                    };
                    self.cdp.sleep_pump(ms)?;
                    let mut m = self.mark("wait", &format!("{ms}ms"), None);
                    if ms > asked {
                        m["stretched_from"] = json!(asked);
                    }
                    Ok(m)
                } else if has_sel {
                    let sel = op["selector"]
                        .as_str()
                        .ok_or("wait selector must be a CSS selector string")?
                        .to_string();
                    let sel_js = js_string(&sel);
                    // Existence is not what a script means by "wait for the success
                    // message": a `display:none` node is in the DOM from first paint,
                    // so the wait returned on its first poll. `visible: false` asks
                    // for the old presence-only test.
                    let want_visible = op["visible"].as_bool().unwrap_or(true);
                    let probe = if want_visible {
                        format!(
                            "(() => {{ const e = document.querySelector({sel_js}); \
                              return !!(e && e.getClientRects().length && \
                                        getComputedStyle(e).visibility !== 'hidden'); }})()"
                        )
                    } else {
                        format!("!!document.querySelector({sel_js})")
                    };
                    // 20 seconds is fine for a page to render something and far too short for
                    // anything that has to think first. A take that waits on a model finishing
                    // its answer should say how long it is prepared to wait, and get told how
                    // long it actually waited when it gives up.
                    let budget = duration_ms(op, "timeout_ms", 20_000)?;
                    let started = std::time::Instant::now();
                    let deadline = started + Duration::from_millis(budget);
                    loop {
                        let v = self.cdp.evaluate(&probe)?;
                        if v.as_bool() == Some(true) {
                            break;
                        }
                        if std::time::Instant::now() > deadline {
                            let what = if want_visible {
                                "never became visible"
                            } else {
                                "never appeared"
                            };
                            return Err(format!(
                                "wait: selector {what} after {:.1}s: {sel}\n  \
                                 raise it with {{\"op\":\"wait\",\"selector\":\"...\",\"timeout_ms\":60000}}, \
                                 or add \"visible\": false to wait for presence only",
                                started.elapsed().as_secs_f64()
                            ));
                        }
                        self.cdp.sleep_pump(100)?;
                    }
                    Ok(self.mark("wait", &sel, None))
                } else {
                    Err("wait needs ms, selector, or speech: true".into())
                }
            }
            "say" => {
                let (text, voice, e) = self.line_of(op)?;
                let (t, v, eng) = (text.clone(), voice.clone(), e.clone());
                let speech = self.pumping(move || crate::tts::speak(&*eng, &t, &v))?;
                let mut m = self.place("say", op, speech, Some(text))?;
                m["voice"] = json!(voice);
                m["engine"] = json!(e.name());
                Ok(m)
            }
            "voice" => {
                let file = op["file"]
                    .as_str()
                    .filter(|f| !f.is_empty())
                    .ok_or("voice needs file: a recorded clip (wav, mp3, m4a)")?
                    .to_string();
                let text = op["text"].as_str().map(String::from);
                let t = text.clone();
                let speech = self
                    .pumping(move || crate::tts::clip_from_file(Path::new(&file), t.as_deref()))?;
                self.place("voice", op, speech, text)
            }
            "mark" => {
                let label = op["label"].as_str().unwrap_or("").to_string();
                Ok(self.mark("mark", &label, None))
            }
            "title" => {
                let now = self.cdp.is_recording().then(|| self.cdp.now_rec());
                let card = crate::motion::title(op, now)?;
                let at = match card.place {
                    crate::motion::Place::End => "end",
                    crate::motion::Place::Cut(_) => "here",
                    _ => "start",
                };
                let secs = card.secs();
                self.cards.push(card);
                Ok(json!({"event": "title", "at": at, "secs": secs}))
            }
            "callout" => {
                if !self.cdp.is_recording() {
                    return Err("callout draws over the take, so it needs start_recording \
                                first; for a card before the take, use title"
                        .into());
                }
                let t = self.cdp.now_rec();
                let card = crate::motion::callout(op, t)?;
                let until = t + card.secs();
                self.cards.push(card);
                let mut m = self.mark("callout", op["text"].as_str().unwrap_or(""), None);
                m["until"] = json!(until);
                Ok(m)
            }
            "frame" => {
                if self.cdp.is_recording() {
                    return Err("frame must come before start_recording: a take cannot \
                                change device halfway through"
                        .into());
                }
                let opts = crate::device::FrameOpts::from_op(op)?;
                let spec = opts.build()?;
                if self.frame_fixed {
                    return Ok(json!({"event": "frame",
                        "platform": self.frame.as_ref().map(|f| f.os.name()).unwrap_or("none"),
                        "note": "settled before launch"}));
                }
                if let (Some(bg), false) = (&opts.background, self.background_fixed) {
                    self.background = crate::backdrop::parse_choice(bg)?;
                }
                if let (Some((css, scale, out)), false) =
                    (spec.as_ref().and_then(|s| s.default_shape()), self.sized)
                {
                    self.resize(css, scale, out)?;
                }
                let name = spec.as_ref().map(|f| f.os.name()).unwrap_or("none");
                self.set_frame(spec)?;
                Ok(json!({"event": "frame", "platform": name,
                          "viewport": [self.css_w, self.css_h], "video": [self.out_size.0, self.out_size.1]}))
            }
            "start_recording" => {
                // Starting over the top of a live take threw its frames away with no
                // word to the caller. The frames are the whole value of a recording,
                // so say so and let the script decide.
                if self.cdp.is_recording() {
                    return Err("already recording; send stop_recording to finish \
                                the take in flight before starting another"
                        .into());
                }
                self.cdp.reclaim_window()?;
                if let Some(p) = op["path"].as_str() {
                    self.out_path = Some(p.to_string());
                }
                // A new take is a new clock. Marks left from the previous one are
                // timestamped against the old rec_t0, so carrying them over would put
                // zooms at times that belong to footage that no longer exists.
                self.marks.clear();
                self.clips.clear();
                // Titles sent before this take are its intro; callouts belong to a take
                // that has already been rendered.
                self.cards
                    .retain(|c| !matches!(c.place, crate::motion::Place::Over(_)));
                self.speech_until = f64::NEG_INFINITY;
                self.rendered = None;
                let max_w = (self.css_w as f64 * self.scale) as u32;
                let max_h = (self.css_h as f64 * self.scale) as u32;
                self.cdp.start_capture(max_w, max_h)?;
                // Nudge a paint so the first frame arrives promptly.
                let _ = self.cdp.evaluate("void 0");
                self.cdp.sleep_pump(200)?;
                Ok(json!({"event": "recording_started"}))
            }
            "stop_recording" => {
                // Teardown is not allowed to lose the take. Every frame is already on
                // disk by the time this runs, so a browser that died at second 55 of a
                // sixty second recording still gets rendered, and the CDP failure is
                // reported alongside the video rather than instead of it.
                //
                // A line still being said is let finish first, or the take cuts it off.
                if self.cdp.is_recording() {
                    let rest =
                        crate::soundtrack::stretch_ms(0, self.cdp.now_rec(), self.speech_until);
                    if rest > 0 {
                        let _ = self.cdp.sleep_pump(rest + 300);
                    }
                }
                let warning = self.cdp.stop_capture_best_effort();
                let out = self
                    .out_path
                    .clone()
                    .unwrap_or_else(|| "kaviri-out.mp4".to_string());
                let n_frames = self.cdp.frames.len();
                let spooled = self.cdp.frames.bytes();
                if n_frames == 0 {
                    self.cdp.frames_release();
                    return Err(match warning {
                        Some(w) => format!("stop_recording: no frames were captured ({w})"),
                        None => "stop_recording: no frames were captured; \
                                 was start_recording sent?"
                            .into(),
                    });
                }
                if let Some(w) = &warning {
                    eprintln!("kaviri: warning: capture ended early: {w}");
                }
                eprintln!(
                    "kaviri: captured {n_frames} frames ({:.1} MB spooled), rendering {out} ...",
                    spooled as f64 / 1_048_576.0
                );
                let framing = self.framing();
                let rendered = crate::zoom::render(
                    &self.cdp.frames,
                    &self.marks,
                    &out,
                    self.css_w,
                    self.css_h,
                    self.out_size,
                    &self.background,
                    framing.as_ref(),
                    self.smooth,
                    self.loop_tail,
                    self.keep_temp,
                );
                // The spool is the take's whole footprint on disk, and on a long
                // recording that is gigabytes. Release it whichever way the render
                // went: in serve mode the process outlives the take by hours.
                self.cdp.frames_release();
                let (dur, n_ev) = rendered?;
                self.rendered = Some((dur, n_ev));
                let mut page_wav = None;
                let audio = match self.cdp.audio.as_ref() {
                    None => None,
                    Some(track) if track.is_silent() => {
                        eprintln!(
                            "kaviri: --audio heard nothing during the take, so the video has no \
                             sound from the page"
                        );
                        Some(false)
                    }
                    Some(track) => {
                        let wav = crate::cdp::session_dir()?
                            .join(format!("audio-{}.wav", std::process::id()));
                        crate::audio::write_wav(track, &wav, dur)?;
                        page_wav = Some(wav);
                        Some(true)
                    }
                };
                let parts = crate::soundtrack::Parts {
                    out: &out,
                    dur,
                    page: page_wav.clone(),
                    clips: &self.clips,
                    cfg: &self.sound,
                    size: self.out_size,
                    keep_temp: self.keep_temp,
                };
                let cdp = &mut self.cdp;
                let sound = crate::soundtrack::finish(&parts, &mut |html, w, h| {
                    cdp.render_html_png(html, w, h)
                });
                if let Some(w) = page_wav {
                    if self.keep_temp {
                        eprintln!("kaviri: kept the take's audio at {}", w.display());
                    } else {
                        let _ = std::fs::remove_file(w);
                    }
                }
                let sound = sound?;
                let cards = std::mem::take(&mut self.cards);
                if !cards.is_empty() && self.loop_tail > 0.0 {
                    eprintln!("kaviri: warning: titles break --loop: the video no longer ends where it starts");
                }
                let size = self.out_size;
                let keep = self.keep_temp;
                /*
                 * The cards are rendered in a browser of their own, launched at 1x for the
                 * length of the render. Rendering them in a tab of the take's browser was
                 * the first version, and under a phone frame it hung: that browser runs at
                 * the frame's forced 3x scale with a heavy page still live in it, and a
                 * 1080x2344 tab beside it never painted. A fresh browser costs a second.
                 */
                let motion = if cards.is_empty() {
                    Ok(Value::Null)
                } else {
                    let mut gfx =
                        Cdp::launch(self.chromium.as_deref(), size.0, size.1, 1.0, false, &[])?;
                    crate::motion::finish(
                        &out,
                        dur,
                        &cards,
                        size,
                        keep,
                        &mut |html, w, h, n, fps, dir, prefix, tr| {
                            gfx.render_html_frames(html, w, h, n, fps, dir, prefix, tr)
                        },
                    )
                };
                let motion = motion?;
                let dur = if motion.is_null() {
                    dur
                } else {
                    motion["duration"].as_f64().unwrap_or(dur)
                };
                let mut result = json!({
                    "event": "recording_rendered", "path": out,
                    "duration": dur, "zoom_events": n_ev,
                    "frames": n_frames,
                    "spooled_bytes": spooled,
                });
                if let Some(a) = audio {
                    result["audio"] = json!(a);
                }
                if !sound.is_null() {
                    result["soundtrack"] = sound;
                }
                if !motion.is_null() {
                    result["motion"] = motion;
                }
                if let Some(w) = warning {
                    result["warning"] = json!(w);
                }
                Ok(result)
            }
            // A question about the page, not an action on it: no mark, no camera, and
            // safe to send in the middle of a take.
            "inspect" => crate::inspect::run(&mut self.cdp, op, self.css_w, self.css_h),
            other => Err(format!("unknown op: {other}")),
        }
    }

    /// The marks of the take in flight (or the one just rendered), in the shape the op
    /// results use, for a caller that wants them after the fact.
    #[allow(dead_code)]
    pub fn marks_json(&self) -> Value {
        Value::Array(
            self.marks
                .iter()
                .map(|m| {
                    json!({"t": m.t, "kind": m.kind, "label": m.label,
                           "box": m.bbox.map(|(x, y, w, h)| vec![x, y, w, h])})
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pointer's paths start where it is and end exactly on the target, since the real
    /// mouse is dispatched along them and the press lands at the end. The settle overshoot
    /// stays far below a pixel on any move a viewport has room for.
    #[test]
    fn the_pointer_paths_start_and_land_exactly() {
        for ease in [smoothstep as fn(f64) -> f64, settle] {
            assert_eq!(ease(0.0), 0.0);
            assert!((ease(1.0) - 1.0).abs() < 1e-12);
            let peak = (0..=1000)
                .map(|i| ease(i as f64 / 1000.0))
                .fold(0.0, f64::max);
            assert!(peak < 1.0015, "overshoot {peak}");
        }
        // The settle is front-loaded like the spring it replaces: most of the way by halfway.
        assert!(settle(0.5) > 0.9, "{}", settle(0.5));
    }

    /// The drawn pointer is placed from the page's own trusted mouse events, so it cannot
    /// trail the real one; a CSS transition or a position spring on it would bring the lag back.
    #[test]
    fn the_drawn_pointer_follows_the_real_mouse_events() {
        assert!(CURSOR_JS.contains("addEventListener('mousemove'"));
        assert!(CURSOR_JS.contains("addEventListener('mousedown'"));
        assert!(!CURSOR_JS.contains("transition:transform"));
        assert!(!CURSOR_JS.contains("KP *"));
    }

    #[test]
    fn cursor_style_defaults_to_soft_and_takes_classic() {
        let c = CursorCfg::parse("auto", 1.75).unwrap();
        assert_eq!(c.style, "soft");
        assert_eq!(c.with_style("classic").unwrap().style, "classic");
        let err = c.with_style("fancy").err().unwrap();
        assert!(err.contains("soft") && err.contains("classic"), "{err}");
    }

    /// The regression this guards: `as_u64` answered `None` for any JSON number
    /// that was not a non-negative integer, so a duration written as a float was
    /// replaced by the default instead of being honoured or rejected.
    #[test]
    fn a_duration_written_as_a_float_is_honoured_not_defaulted() {
        let op = json!({"timeout_ms": 180000.0, "typewriter_ms": 62.5});
        assert_eq!(duration_ms(&op, "timeout_ms", 20_000), Ok(180_000));
        assert_eq!(duration_ms(&op, "typewriter_ms", 18), Ok(63));
    }

    #[test]
    fn a_missing_duration_falls_back_and_a_bad_one_is_an_error() {
        let op = json!({"ms": "800", "bad": -1, "worse": null});
        assert_eq!(duration_ms(&op, "absent", 42), Ok(42));
        assert_eq!(duration_ms(&op, "worse", 42), Ok(42));
        // A stringified number is what a shell or a template that stringifies
        // everything produces, and it used to be silently ignored.
        assert!(duration_ms(&op, "ms", 0).is_err());
        assert!(duration_ms(&op, "bad", 0).is_err());
    }

    #[test]
    fn a_chord_parses_into_held_modifiers_and_one_key() {
        let (mods, k) = parse_chord("Meta+Shift+k").unwrap();
        assert_eq!(mods, vec!["Meta", "Shift"]);
        assert_eq!((k.key.as_str(), k.code.as_str(), k.vk), ("k", "KeyK", 75));
        let (mods, k) = parse_chord("ArrowDown").unwrap();
        assert!(mods.is_empty());
        assert_eq!((k.code.as_str(), k.vk, k.text), ("ArrowDown", 40, None));
        // The regression: a capital letter in a chord also held Shift, so `Meta+L` reached the
        // page as Command-Shift-L and `Control+Alt+N` as Control-Alt-Shift-N.
        for chord in ["Meta+L", "Control+Alt+N"] {
            let (mods, k) = parse_chord(chord).unwrap();
            assert!(!mods.contains(&"Shift"), "{chord} held Shift");
            assert_eq!(k.key, k.key.to_ascii_lowercase());
        }
        let (mods, k) = parse_chord("cmd+l").unwrap();
        assert_eq!(mods, vec!["Meta"]);
        assert_eq!(k.code, "KeyL");
    }

    /// `?` is Shift+Slash on the keyboard it pretends to be, and a page that listens for
    /// `e.shiftKey` has to see the Shift, or a help overlay bound to `?` never opens.
    #[test]
    fn a_shifted_character_holds_shift_and_a_literal_plus_parses() {
        let (mods, k) = parse_chord("?").unwrap();
        assert_eq!(mods, vec!["Shift"]);
        assert_eq!((k.code.as_str(), k.text.as_deref()), ("Slash", Some("?")));
        let (mods, k) = parse_chord("F").unwrap();
        assert_eq!(mods, vec!["Shift"]);
        assert_eq!(k.code, "KeyF");
        let (mods, k) = parse_chord("Meta+Shift+P").unwrap();
        assert_eq!(mods, vec!["Meta", "Shift"]);
        assert_eq!(k.key, "P");
        let (mods, k) = parse_chord("+").unwrap();
        assert_eq!(mods, vec!["Shift"]);
        assert_eq!(k.code, "Equal");
        let (_, k) = parse_chord("Control++").unwrap();
        assert_eq!(k.key, "+");
        let (_, k) = parse_chord("Space").unwrap();
        assert_eq!((k.key.as_str(), k.vk), (" ", 32));
    }

    #[test]
    fn an_unknown_key_or_modifier_is_named_in_the_error() {
        assert!(parse_chord("Hyper+k").unwrap_err().contains("Hyper"));
        assert!(parse_chord("Enterr").unwrap_err().contains("Enterr"));
        assert!(parse_chord("").is_err());
        assert!(parse_chord("é").is_err());
    }
}
