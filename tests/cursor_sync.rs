//! The drawn cursor and the page agree about where the mouse is.
//!
//! Ignored by default because it needs Chromium and ffmpeg:
//!
//!   cargo test --release --test cursor_sync -- --ignored
//!
//! It films `tests/fixtures/cursor-sync.jsonl` against `tests/fixtures/cursor-sync.html`, a page
//! whose boxes change colour on the event itself (mouseenter green, mousedown red, mouseup
//! yellow, mouseleave back to blue) and has nothing darker than the cursor's body on it. Then
//! it reads the un-zoomed capture back frame by frame, finds the drawn tip by its dark pixels,
//! and checks, at every frame where a box changes state:
//!
//! - a hover flips on the frame the drawn tip crosses into the box: inside the box on that
//!   frame, outside it on the frame before (a few CSS px of tolerance for the tip's outline);
//! - a press shows on the page within one output frame of the drawn press (the pointer
//!   shrinking), with the tip inside the box.
//!
//! The take scrolls before its last click, and runs once plainly and once at --scale 2 with
//! --slowmo 4, where the drawn cursor's clock and the frames' clock are both page time.
//!
//! What it caught: the soft pointer's position was a spring in the page chasing the real
//! mouse, so a 700ms hover lit a box up with the drawn tip still 80 to 220 CSS px short of it,
//! and a click moved the real mouse only when it pressed, so the box under a click lit up
//! 400ms after the drawn pointer had arrived and stopped.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn ffmpeg() -> String {
    std::env::var("KAVIRI_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

/// The take is read at the viewport's size, so one pixel is one CSS px at any --scale.
const W: usize = 1100;
const H: usize = 700;
/// How far the tip may sit on the wrong side of an edge, in CSS px: the outline round the
/// pointer's tip, and the box edge's antialiasing.
const TOL: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Idle,
    Enter,
    Down,
    Up,
}

#[derive(Debug)]
struct Frame {
    tip: Option<(i64, i64)>,
    /// Dark pixels: the pointer's body. It shrinks when the pointer presses.
    area: usize,
    /// The one box not in its idle colour, if any: its state and its box in CSS px.
    active: Option<(State, (i64, i64, i64, i64))>,
}

fn classify(px: &[u8]) -> Option<State> {
    let near = |c: (i32, i32, i32)| {
        (px[0] as i32 - c.0).abs() < 40
            && (px[1] as i32 - c.1).abs() < 40
            && (px[2] as i32 - c.2).abs() < 40
    };
    if near((0x00, 0xc0, 0x40)) {
        Some(State::Enter)
    } else if near((0xff, 0x20, 0x20)) {
        Some(State::Down)
    } else if near((0xff, 0xd0, 0x00)) {
        Some(State::Up)
    } else {
        None
    }
}

fn summarise(rgb: &[u8]) -> Frame {
    let mut tip: Option<(i64, i64)> = None;
    let mut area = 0;
    let mut boxes: Vec<(State, usize, i64, i64, i64, i64)> = Vec::new();
    for y in 0..H {
        for x in 0..W {
            let p = &rgb[(y * W + x) * 3..(y * W + x) * 3 + 3];
            if p[0] < 60 && p[1] < 60 && p[2] < 60 {
                area += 1;
                let (xi, yi) = (x as i64, y as i64);
                if tip.map_or(true, |(tx, ty)| xi + yi < tx + ty) {
                    tip = Some((xi, yi));
                }
            } else if let Some(s) = classify(p) {
                let (xi, yi) = (x as i64, y as i64);
                match boxes.iter_mut().find(|b| b.0 == s) {
                    Some(b) => {
                        b.1 += 1;
                        b.2 = b.2.min(xi);
                        b.3 = b.3.min(yi);
                        b.4 = b.4.max(xi + 1);
                        b.5 = b.5.max(yi + 1);
                    }
                    None => boxes.push((s, 1, xi, yi, xi + 1, yi + 1)),
                }
            }
        }
    }
    let active = boxes
        .into_iter()
        .filter(|b| b.1 > 400)
        .max_by_key(|b| b.1)
        .map(|b| (b.0, (b.2, b.3, b.4, b.5)));
    Frame { tip, area, active }
}

/// Signed distance from the tip to the box: positive inside (to the nearest edge), negative
/// outside.
fn signed(tip: (i64, i64), b: (i64, i64, i64, i64)) -> f64 {
    let (x, y) = tip;
    let (x0, y0, x1, y1) = b;
    if x >= x0 && x < x1 && y >= y0 && y < y1 {
        return (x - x0).min(x1 - 1 - x).min(y - y0).min(y1 - 1 - y) as f64;
    }
    let dx = (x0 - x).max(0).max(x - (x1 - 1)) as f64;
    let dy = (y0 - y).max(0).max(y - (y1 - 1)) as f64;
    -(dx * dx + dy * dy).sqrt()
}

fn read_frames(video: &Path) -> Vec<Frame> {
    let mut child = Command::new(ffmpeg())
        .args(["-v", "error", "-i"])
        .arg(video)
        .args([
            "-vf",
            &format!("scale={W}:{H}:flags=area"),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .expect("run ffmpeg");
    let mut out = child.stdout.take().unwrap();
    let mut buf = vec![0u8; W * H * 3];
    let mut frames = Vec::new();
    while out.read_exact(&mut buf).is_ok() {
        frames.push(summarise(&buf));
    }
    assert!(
        child.wait().unwrap().success(),
        "ffmpeg could not read {video:?}"
    );
    frames
}

/// Film the fixture and return the un-zoomed capture, and the directories to remove.
fn film(dir: &Path, extra: &[&str]) -> (PathBuf, Vec<PathBuf>) {
    let out = dir.join("take.mp4");
    let run = Command::new(env!("CARGO_BIN_EXE_kaviri"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["record", "--script", "tests/fixtures/cursor-sync.jsonl"])
        .args(["--width", "1100", "--height", "700", "--background", "none"])
        .arg("--keep-temp")
        .args(extra)
        .arg("--out")
        .arg(&out)
        .output()
        .expect("run kaviri");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "kaviri failed:\n{stderr}");
    // --keep-temp is how the capture before the camera is reached; both of what it keeps go.
    let mut trash = Vec::new();
    let mut raw = None;
    for line in stderr.lines() {
        if let Some(d) = line.strip_prefix("kaviri: render intermediates kept in ") {
            let d = PathBuf::from(d.trim());
            raw = Some(d.join("raw.mp4"));
            trash.push(d);
        } else if let Some(i) = line.find("captured frames kept at ") {
            let spool = PathBuf::from(line[i + "captured frames kept at ".len()..].trim());
            if let Some(p) = spool.parent() {
                trash.push(p.to_path_buf());
            }
        }
    }
    (
        raw.expect("kaviri did not say where it kept raw.mp4"),
        trash,
    )
}

fn check(frames: &[Frame], label: &str) {
    let mut prev = State::Idle;
    let mut hovers = 0;
    let mut presses = 0;
    let mut problems = Vec::new();
    for i in 1..frames.len() {
        let state = frames[i].active.map_or(State::Idle, |a| a.0);
        let from = prev;
        prev = state;
        if state == from {
            continue;
        }
        let Some((_, b)) = frames[i].active else {
            continue;
        };
        // Pressed and released inside one frame reads as idle or hovered straight to up.
        let press = state == State::Down || (state == State::Up && from != State::Down);
        let hover = state == State::Enter;
        if !press && !hover {
            continue;
        }
        let (Some(now), Some(before)) = (frames[i].tip, frames[i - 1].tip) else {
            problems.push(format!("frame {i}: no cursor in shot"));
            continue;
        };
        let d_now = signed(now, b);
        let d_before = signed(before, b);
        if d_now < -TOL {
            problems.push(format!(
                "frame {i}: the page reacted ({state:?}) with the drawn tip {:.0} CSS px outside the box",
                -d_now
            ));
        }
        if hover {
            hovers += 1;
            if d_before > TOL {
                problems.push(format!(
                    "frame {i}: the hover came late, the drawn tip was already {d_before:.0} CSS px inside the frame before"
                ));
            }
        }
        if press {
            presses += 1;
            // The drawn press: the first frame the pointer's dark area drops under 92% of what
            // it was over the eight frames before.
            let dip = (i.saturating_sub(30).max(8)..(i + 10).min(frames.len())).find(|&j| {
                let mut base: Vec<usize> = frames[j - 8..j].iter().map(|f| f.area).collect();
                base.sort_unstable();
                let median = base[4];
                median > 0 && (frames[j].area as f64) < 0.92 * median as f64
            });
            match dip {
                None => problems.push(format!("frame {i}: no drawn press found near the click")),
                Some(j) if (j as i64 - i as i64).abs() > 1 => problems.push(format!(
                    "frame {i}: the page pressed {} frames {} the drawn press (frame {j})",
                    (j as i64 - i as i64).abs(),
                    if j > i { "before" } else { "after" }
                )),
                Some(_) => {}
            }
        }
    }
    assert!(
        hovers >= 3 && presses >= 2,
        "{label}: expected the hover over #a, #b and #c and two clicks, saw {hovers} hovers and {presses} presses"
    );
    assert!(problems.is_empty(), "{label}:\n  {}", problems.join("\n  "));
}

#[test]
#[ignore]
fn the_page_reacts_where_and_when_the_drawn_cursor_does() {
    let dir = std::env::temp_dir().join(format!("kaviri-cursor-sync-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (label, extra) in [
        ("scale 1, slowmo 1", &["--scale", "1"][..]),
        ("scale 2, slowmo 4", &["--scale", "2", "--slowmo", "4"][..]),
    ] {
        let (raw, trash) = film(&dir, extra);
        let frames = read_frames(&raw);
        for t in trash {
            let _ = std::fs::remove_dir_all(t);
        }
        check(&frames, label);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
