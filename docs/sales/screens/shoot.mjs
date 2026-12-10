// Screenshots and checks for site/ci/. Not part of the site and not deployed.
//
// Serve the site first, from the repo root:
//   (cd site && python3 -m http.server 8787 --bind 127.0.0.1)
// Then run, borrowing an existing Playwright install read-only (nothing is installed here):
//   NODE_PATH=/path/to/node_modules node docs/sales/screens/shoot.mjs
//
// Optional: BASE (default http://127.0.0.1:8787), CHROMIUM (a browser binary to use when
// Playwright's own revision is not downloaded). Exits non-zero if any check fails.

import { createRequire } from "node:module";
import { existsSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url); // honours NODE_PATH, which ESM import does not
const { chromium } = require("playwright");

const here = dirname(fileURLToPath(import.meta.url));
const base = process.env.BASE || "http://127.0.0.1:8787";
const url = `${base}/ci/`;

// Playwright's pinned revision may not be downloaded; fall back to any headless shell or
// Chromium already in the cache.
function findBrowser() {
  if (process.env.CHROMIUM) return process.env.CHROMIUM;
  const cache = join(homedir(), ".cache", "ms-playwright");
  if (!existsSync(cache)) return undefined;
  for (const dir of readdirSync(cache).sort().reverse()) {
    for (const rel of ["chrome-headless-shell-linux64/chrome-headless-shell", "chrome-linux64/chrome", "chrome-linux/chrome"]) {
      const p = join(cache, dir, rel);
      if (existsSync(p)) return p;
    }
  }
  return undefined;
}

const results = [];
const check = (name, ok, detail = "") => { results.push({ name, ok: !!ok, detail }); };

async function launch() {
  try {
    return await chromium.launch();
  } catch (e) {
    const executablePath = findBrowser();
    if (!executablePath) throw e;
    console.error(`playwright's own chromium is missing; using ${executablePath}`);
    return await chromium.launch({ executablePath });
  }
}

const browser = await launch();
try {
  for (const vp of [
    { name: "desktop", width: 1440, height: 900, out: "ci-desktop.png" },
    { name: "mobile", width: 390, height: 844, out: "ci-mobile.png", mobile: true },
  ]) {
    const ctx = await browser.newContext({
      viewport: { width: vp.width, height: vp.height },
      deviceScaleFactor: vp.mobile ? 2 : 1,
      isMobile: !!vp.mobile,
      hasTouch: !!vp.mobile,
    });
    const page = await ctx.newPage();
    const errors = [];
    const offsite = [];
    const failed = [];
    page.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
    page.on("pageerror", (e) => errors.push(String(e)));
    page.on("request", (r) => { if (!r.url().startsWith(base) && !r.url().startsWith("data:")) offsite.push(r.url()); });
    page.on("response", (r) => { if (r.status() >= 400) failed.push(`${r.status()} ${r.url()}`); });

    await page.goto(url, { waitUntil: "networkidle" });
    await page.evaluate(() => document.fonts.ready);
    await page.waitForTimeout(400);

    const facts = await page.evaluate(() => {
      const q = (s) => Array.from(document.querySelectorAll(s));
      const cta = document.querySelector('[data-cta="pilot"]');
      return {
        scrollWidth: document.scrollingElement.scrollWidth,
        h1: q("h1").length,
        robots: document.querySelector('meta[name="robots"]')?.content || "",
        imgs: q("img").length,
        imgsNoAlt: q("img").filter((i) => !i.hasAttribute("alt")).length,
        videos: q("video").map((v) => ({ controls: v.controls, muted: v.muted, playsinline: v.hasAttribute("playsinline"), described: !!document.getElementById(v.getAttribute("aria-describedby") || "-") })),
        inlineScripts: q("script:not([src])").length,
        forms: q("form").length,
        mailto: q('a[href^="mailto:"]').length,
        ctaTag: cta?.tagName || null,
        ctaHref: cta?.getAttribute("href") ?? null,
        ctaDisabled: cta ? (cta.disabled === true || cta.getAttribute("aria-disabled") === "true") : false,
        ctaInForm: !!cta?.closest("form"),
        hypothesis: document.documentElement.outerHTML.includes("<!-- HYPOTHESIS: $750 done-for-you offer, not validated; CTA intentionally inert -->"),
        landmarks: { header: q("header").length, main: q("main").length, nav: q("nav").length, footer: q("footer").length },
      };
    });

    const p = `${vp.name}: `;
    check(p + "no console errors", errors.length === 0, errors.join(" | "));
    check(p + "no failed responses", failed.length === 0, failed.join(" | "));
    check(p + "no requests leave the local server", offsite.length === 0, offsite.join(" | "));
    if (vp.mobile) check(p + `no horizontal overflow (scrollWidth ${facts.scrollWidth} <= 390)`, facts.scrollWidth <= 390);
    check(p + "exactly one h1", facts.h1 === 1, String(facts.h1));
    check(p + "robots noindex", facts.robots === "noindex", facts.robots);
    check(p + `every img has alt (${facts.imgs} img elements)`, facts.imgsNoAlt === 0);
    check(p + "videos have controls, muted, playsinline and a description", facts.videos.length === 2 && facts.videos.every((v) => v.controls && v.muted && v.playsinline && v.described), JSON.stringify(facts.videos));
    check(p + "no inline script (CSP script-src 'self')", facts.inlineScripts === 0, String(facts.inlineScripts));
    check(p + "no form, no mailto", facts.forms === 0 && facts.mailto === 0, `forms=${facts.forms} mailto=${facts.mailto}`);
    check(p + "CTA has no live href and is disabled", facts.ctaTag && (facts.ctaHref === null || facts.ctaHref === "#") && facts.ctaDisabled && !facts.ctaInForm, JSON.stringify({ tag: facts.ctaTag, href: facts.ctaHref, disabled: facts.ctaDisabled }));
    check(p + "hypothesis comment present", facts.hypothesis);
    check(p + "landmarks header/nav/main/footer", Object.values(facts.landmarks).every((n) => n >= 1), JSON.stringify(facts.landmarks));

    const out = join(here, vp.out);
    await page.screenshot({ path: out, fullPage: true });
    console.log(`screenshot: ${out}`);
    await ctx.close();
  }
} finally {
  await browser.close();
}

for (const r of results) console.log(`${r.ok ? "PASS" : "FAIL"}  ${r.name}${r.detail && !r.ok ? `  -> ${r.detail}` : ""}`);
const bad = results.filter((r) => !r.ok).length;
console.log(bad ? `${bad} check(s) failed` : `all ${results.length} checks passed`);
process.exit(bad ? 1 : 0);
