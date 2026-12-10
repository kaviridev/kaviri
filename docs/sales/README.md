# docs/sales/

Private - local only - not published.

A sales walkthrough for a prospect call, and the screenshots of the draft `/ci/` page. Nothing
here is deployed: wrangler uploads `site/` and nothing above it, and `docs/` is outside it.
Nothing here links to a form, a payment page or an email address.

| file | what it is |
|---|---|
| `index.html` | the walkthrough: before, after, free tool vs the $750 setup pilot (a hypothesis), talk track, objections. One file, inline CSS, no JavaScript, no network requests |
| `screens/ci-desktop.png`, `screens/ci-mobile.png` | full-page shots of `site/ci/` at 1440x900 and 390x844 |
| `screens/shoot.mjs` | takes those shots and checks the page (overflow, console errors, alt text, the inert button) |

## Opening it

The videos it plays are `demos/2026-12-10/kaviri-wide.mp4` and `kaviri-vertical.mp4`, which are
local files and not committed (`*.mp4` is gitignored). Without them the page still opens and
shows the posters.

Straight from disk works, but browsers will not load the caption tracks from `file://`:

```sh
xdg-open docs/sales/index.html      # macOS: open docs/sales/index.html
```

Served from the repo root, captions included:

```sh
python3 -m http.server 8000 --bind 127.0.0.1
# then open http://127.0.0.1:8000/docs/sales/
```

## Re-taking the screenshots

Serve the site, then run the script with an existing Playwright install borrowed read-only
through `NODE_PATH` (nothing is installed into this repo):

```sh
(cd site && python3 -m http.server 8787 --bind 127.0.0.1) &
NODE_PATH=/path/to/node_modules node docs/sales/screens/shoot.mjs
```

`BASE=http://127.0.0.1:<port>` points it at another port, and `CHROMIUM=<binary>` at a browser
when Playwright's own revision is not downloaded (it also looks in `~/.cache/ms-playwright`).
It exits non-zero if any check fails.
