# Proof: CI takes can speak (2026-12-10)

Recorded by Claude (Opus) on the local machine, not in hosted CI. No workflow was run on
GitHub for this; the action's step bodies were run locally, as described below.

## Root cause

Every take the action filmed was silent because the action could not make sound:

- `action.yml` had no input that reached `--tts`, `--voice`, `--captions`, `--music`,
  `--voiceover` or `--audio`, and its Record step builds kaviri's argv itself.
- It never installed Piper. Piper is fetched by `kaviri doctor --fix`, not bundled (it
  carries espeak-ng, which is GPL), so a fresh runner has none, and `record` refuses a script
  with a `say` op before the browser starts (`src/tts.rs`, `Piper::synth` via `find_piper`).
- `examples/demo.jsonl`, the script demo.yml films, has no `say` op, and a take with no sound
  source has no audio stream at all (`examples/kaviri-readme.mp4`: one h264 stream, nothing
  else).

Reproduced locally with the unchanged Record step, a script with one `say` op and an empty
`XDG_CACHE_HOME` standing in for a fresh runner (the real `~/.cache/kaviri` untouched):

```
kaviri: error: Piper is not installed; run kaviri doctor --fix, set KAVIRI_PIPER, or record with --tts none
exit=1
```

Nothing in `src/` was wrong. Given a speech engine, kaviri narrates as documented.

Second, smaller: under `uses: ./`, `github.action_path` ends in `/./`, and `actions/cache`
rejects a path with a `.` segment, so `target/` was never cached. That warning was reported
from run 48180085516; its log was not re-read here (no access from this session). The path
normalisation was checked locally (`cd /x/./ && pwd -P` prints `/x`).

## Fix (`action.yml`, no Rust touched)

- New inputs `tts`, `voice`, `captions`, `music` and `args` (any other `record` flags, split
  on whitespace with `read -ra`, never evaluated). All pass through `env:`, none through
  `${{ }}` in a `run:` body. All default to empty, so an existing workflow records exactly as
  before.
- New step **Install the speech engine**: runs `kaviri doctor --fix` (plus `--voice`) only when
  the script has a `"op":"say"` and the engine is Piper. `~/.cache/kaviri` is added to the build
  cache, so later runs do not download it again.
- The setup step writes the resolved action path to `steps.setup.outputs.dir`, and the cache
  uses `<dir>/target`.

The pull request comment step was skipped in that run by design: demo.yml does not set
`comment: true` and grants only `contents: read`. That is left as it is.

## The take

`examples/index.html` gained a **Live tracking** status chip in the header (it also fixes the
`header span` rule that floated the logo to the middle). `take.jsonl` is seven lines of
narration in the default local Piper voice (`en_US-ljspeech-medium`) around typing an address,
clicking Track, and hovering the new chip.

## Commands

The page, as demo.yml serves it:

```sh
python3 -m http.server 8099 --directory examples &
```

Each take ran the exact `run:` bodies of action.yml's **Install the speech engine** and
**Record** steps, pulled out of the file with a YAML parser and executed with the environment
the action sets: `ACTION_PATH` = the repo, `KAVIRI_CHROMIUM_ARGS='--no-sandbox
--disable-dev-shm-usage '`, `TMPDIR` = a runner-temp directory, and `XDG_CACHE_HOME` = a cache
directory that the new step had filled from empty. The binary is `target/release/kaviri`
(`cargo build --release -j 2 --locked`, already up to date: `src/` is unchanged since 35cf9f3).
`run-action-steps.sh` is a local scratch harness, not committed. One take at a time:

```sh
SCRIPT=demos/2026-12-10/take.jsonl OUT=demos/2026-12-10/kaviri-wide.mp4 \
  PRESET=landscape BACKGROUND=brand/backgrounds/take-green.png SCALE=2 SLOWMO=1 \
  run-action-steps.sh
SCRIPT=demos/2026-12-10/take.jsonl OUT=demos/2026-12-10/kaviri-vertical.mp4 \
  PRESET=tiktok BACKGROUND=brand/backgrounds/take-green.png SCALE=2 SLOWMO=1 \
  run-action-steps.sh
```

which comes down to:

```sh
target/release/kaviri record --script demos/2026-12-10/take.jsonl \
  --out demos/2026-12-10/kaviri-wide.mp4 \
  --background brand/backgrounds/take-green.png --scale 2 --preset landscape
```

Then demo.yml's **Check it is a real video** and **Check the page actually moved** bodies,
pulled out of the workflow the same way, against each file, and `ffprobe`.

## Results

| | wide | vertical |
|---|---|---|
| duration (ffprobe) | 37.20 s | 37.30 s |
| video | h264 1920x1080 | h264 1080x1920 |
| audio | aac, 48000 Hz, stereo | aac, 48000 Hz, stereo |
| loudness (volumedetect) | mean -20.9 dB, max -1.4 dB | mean -20.9 dB, max -1.5 dB |
| first-to-last PSNR | 26.08 dB (pass, < 50) | 24.79 dB (pass, < 50) |
| duration check (> 2 s) | pass | pass |
| `soundtrack` | narration, 7 lines, -16 LUFS target, measured -17.47 | narration, 7 lines, measured -17.44 |
| `zoom_events` | 2 | 2 |

```
=== demos/2026-12-10/kaviri-wide.mp4
stream|index=0|codec_name=h264|codec_type=video|width=1920|height=1080
stream|index=1|codec_name=aac|codec_type=audio|sample_rate=48000|channels=2
format|duration=37.200000
=== demos/2026-12-10/kaviri-vertical.mp4
stream|index=0|codec_name=h264|codec_type=video|width=1080|height=1920
stream|index=1|codec_name=aac|codec_type=audio|sample_rate=48000|channels=2
format|duration=37.300000
```

## Caveats

- The machine was under heavy load, and kaviri reported `the browser produced 4 frames a
  second` for both takes, so the motion is choppy. Re-recording with `slowmo: 8` would smooth it
  at eight times the wall time. This affects the picture, not the sound.
- Hosted CI is unverified: no workflow ran on GitHub, and `act` or Docker was not used. The
  cache path fix in particular can only be confirmed by the next hosted run's cache post-step.
- The MP4s, `.srt` and `.vtt` are local files and are not committed (MP4s are gitignored by
  design).

## Re-record at full frame rate (14:22-14:30, UTC+2)

The first pair above was captured at about 4 frames a second on a loaded machine, so the motion
was choppy. Both takes were filmed again through the same harness (the action's own "Install the
speech engine" and "Record" step bodies) with `SLOWMO=4`, which is the action's `slowmo: 4` input.
The wide take captured 1123 real frames. These are now `kaviri-wide.mp4` and `kaviri-vertical.mp4`;
the first pass is kept locally in `first-pass/`.

| | `kaviri-wide.mp4` | `kaviri-vertical.mp4` |
|---|---|---|
| preset | landscape | tiktok |
| duration | 36.23 s | 36.30 s |
| video | h264 1920x1080, 30 fps | h264 1080x1920, 30 fps |
| audio | aac 48 kHz stereo, mean -20.9 dB, max -1.6 dB | aac 48 kHz stereo, mean -20.8 dB, max -1.3 dB |
| duration > 2 s | pass | pass |
| first-to-last PSNR < 50 dB | 26.08 dB, pass | 24.80 dB, pass |

Wall time per take: about 230 s (wide) and 215 s (vertical) at `--scale 2 --slowmo 4`.
The re-record and these checks were run and verified by Grok Bot.
