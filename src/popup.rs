//! Extension popups, filmed.
//!
//! A headless browser has no toolbar, so an extension's popup has nowhere to open: the
//! surface Chrome would show it on does not exist. What does exist is the popup's own
//! page, `chrome-extension://<id>/<default_popup>`, and that page is the popup: the same
//! document, the same scripts, the same messages to the extension's background.
//!
//! So kaviri opens that page in a window of its own, sizes it the way Chrome sizes a
//! popup (to its content, at most 800 x 600), and mirrors it into the filmed page as an
//! overlay hanging from the top right, where a toolbar popup hangs. The mirror refreshes
//! on the same pump that captures frames. A `click` or `hover` with `"popup": true` moves
//! the drawn pointer over the overlay and sends the real input to the real popup page,
//! so whatever the popup does (switch a site to dark mode, save a page) happens for real
//! and is filmed in the page behind it.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// An unpacked extension as far as filming its popup needs.
#[derive(Debug, Clone)]
pub struct Ext {
    pub id: String,
    pub name: String,
    /// The popup page, relative to the extension's folder, if it has one.
    pub popup: Option<String>,
}

/// A popup open in its own window and mirrored into the filmed page.
pub struct Mirror {
    pub target_id: String,
    pub session_id: String,
    /// The popup's size in CSS pixels.
    pub w: f64,
    pub h: f64,
    /// When the overlay was last refreshed, and a fingerprint of what it shows, so an
    /// unchanged popup costs a screenshot and nothing more.
    pub last: Option<Instant>,
    pub shown: u64,
}

/// How often the mirror is refreshed, in wall-clock time.
pub const REFRESH_MS: u128 = 66;

/// Chrome's ceiling on a popup's size.
pub const MAX_W: f64 = 800.0;
pub const MAX_H: f64 = 600.0;

/// The ID Chrome gives an unpacked extension: the first 128 bits of a SHA-256, each hex
/// digit written as a letter from `a` to `p`. Over the manifest's `key` when it has one
/// (which is how a published extension keeps its store ID when loaded unpacked), and over
/// the folder's absolute path when it does not.
pub fn extension_id(dir: &Path, manifest: &Value) -> String {
    use base64::Engine;
    let digest = match manifest["key"]
        .as_str()
        .and_then(|k| base64::engine::general_purpose::STANDARD.decode(k).ok())
    {
        Some(der) => Sha256::digest(&der),
        None => {
            #[cfg(unix)]
            let bytes = {
                use std::os::unix::ffi::OsStrExt;
                dir.as_os_str().as_bytes().to_vec()
            };
            #[cfg(not(unix))]
            let bytes = dir.to_string_lossy().as_bytes().to_vec();
            Sha256::digest(&bytes)
        }
    };
    digest[..16]
        .iter()
        .flat_map(|b| [b >> 4, b & 0x0f])
        .map(|n| (b'a' + n) as char)
        .collect()
}

/// Read what kaviri needs from an extension folder that `resolve_extension` accepted.
pub fn describe(dir: &Path) -> Result<Ext, String> {
    let text = std::fs::read_to_string(dir.join("manifest.json"))
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    // Chrome tolerates comments in a manifest; a strict parser does not.
    let manifest: Value = serde_json::from_str(&text)
        .or_else(|_| serde_json::from_str(&strip_comments(&text)))
        .map_err(|e| format!("{}/manifest.json: {e}", dir.display()))?;
    let raw_name = manifest["name"].as_str().unwrap_or("");
    let name = localise(dir, &manifest, raw_name);
    let popup = ["action", "browser_action", "page_action"]
        .iter()
        .find_map(|k| manifest[k]["default_popup"].as_str())
        .filter(|p| !p.is_empty())
        .map(|p| p.trim_start_matches('/').to_string());
    Ok(Ext {
        id: extension_id(dir, &manifest),
        name: if name.is_empty() {
            dir.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            name
        },
        popup,
    })
}

/// `__MSG_extName__` and friends, looked up in the default locale.
fn localise(dir: &Path, manifest: &Value, s: &str) -> String {
    let Some(key) = s.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")) else {
        return s.to_string();
    };
    let locale = manifest["default_locale"].as_str().unwrap_or("en");
    let path = dir.join("_locales").join(locale).join("messages.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return s.to_string();
    };
    let Ok(messages) = serde_json::from_str::<Value>(&text) else {
        return s.to_string();
    };
    // Message names are case-insensitive.
    messages
        .as_object()
        .and_then(|m| {
            m.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .and_then(|(_, v)| v["message"].as_str())
        })
        .unwrap_or(s)
        .to_string()
}

fn strip_comments(s: &str) -> String {
    s.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The extension a `popup` op means: one whose name or folder contains `want`, or the
/// only one loaded when it names none.
pub fn pick(dirs: &[PathBuf], want: Option<&str>) -> Result<Ext, String> {
    if dirs.is_empty() {
        return Err("popup: no extensions are loaded; pass --extension <dir>".into());
    }
    let all = dirs
        .iter()
        .map(|d| describe(d).map(|e| (d, e)))
        .collect::<Result<Vec<_>, _>>()?;
    let names = || {
        all.iter()
            .map(|(_, e)| e.name.clone())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let found: Vec<&(&PathBuf, Ext)> = match want {
        None => all.iter().collect(),
        Some(w) => {
            let w = w.to_lowercase();
            all.iter()
                .filter(|(d, e)| {
                    e.name.to_lowercase().contains(&w)
                        || e.id == w
                        || d.file_name()
                            .is_some_and(|n| n.to_string_lossy().to_lowercase().contains(&w))
                })
                .collect()
        }
    };
    match found.as_slice() {
        [(_, e)] => Ok(e.clone()),
        [] => Err(format!(
            "popup: no loaded extension matches {:?}; loaded: {}",
            want.unwrap_or(""),
            names()
        )),
        _ => Err(format!(
            "popup: more than one loaded extension matches; say which with \"extension\": {}",
            names()
        )),
    }
}

/// The overlay in the filmed page. Called with the popup's picture (or null to keep the
/// current one) and its size; creates the overlay if the page has none (a navigation
/// throws it away) and returns where it sits, `[x, y, w, h]` in CSS pixels.
pub fn overlay_js(src: Option<&str>, w: f64, h: f64) -> String {
    let src = match src {
        Some(s) => serde_json::to_string(s).unwrap_or_else(|_| "null".into()),
        None => "null".into(),
    };
    format!(
        r#"((src, w, h) => {{
  let host = document.getElementById('__kaviri_popup');
  if (!host) {{
    host = document.createElement('div');
    host.id = '__kaviri_popup';
    host.style.cssText = 'all:initial;position:fixed;top:2px;right:10px;z-index:2147483647;pointer-events:auto';
    const root = host.attachShadow({{ mode: 'open' }});
    root.innerHTML = '<style>' +
      '.p{{border-radius:10px;overflow:hidden;background:#fff;transform-origin:top right;' +
      'box-shadow:0 0 0 .5px rgba(0,0,0,.2),0 14px 36px rgba(0,0,0,.28),0 3px 8px rgba(0,0,0,.16);' +
      'animation:k .16s ease-out both}}' +
      '@keyframes k{{from{{opacity:0;transform:translateY(-6px) scale(.97)}}}}' +
      'img{{display:block}}</style><div class="p"><img alt=""></div>';
    document.documentElement.appendChild(host);
  }}
  const img = host.shadowRoot.querySelector('img');
  img.style.width = w + 'px';
  img.style.height = h + 'px';
  if (src) img.src = src;
  const b = host.shadowRoot.querySelector('.p').getBoundingClientRect();
  return [b.left, b.top, b.width, b.height];
}})({src}, {w}, {h})"#
    )
}

/// Take the overlay out of the filmed page.
pub const OVERLAY_REMOVE_JS: &str = "document.getElementById('__kaviri_popup')?.remove()";

/// The popup's natural size: what its document wants at a tiny viewport, the way Chrome
/// grows a popup from nothing to fit its content.
pub const MEASURE_JS: &str = r#"(() => {
  const d = document.documentElement, b = document.body;
  const w = Math.max(d.scrollWidth, b ? b.scrollWidth : 0, b ? b.offsetWidth : 0);
  const h = Math.max(d.scrollHeight, b ? b.scrollHeight : 0, b ? b.offsetHeight : 0);
  return [w, h, document.readyState];
})()"#;

/// What a script can act on in the popup: each visible control with a selector that
/// reaches it and the text it shows, so a script can be written without reading the
/// extension's source. Returned in the `popup` op's result.
pub const CONTROLS_JS: &str = r#"(() => {
  const sel = (e) => {
    if (e.id && document.querySelectorAll('#' + CSS.escape(e.id)).length === 1) return '#' + CSS.escape(e.id);
    const path = [];
    for (let n = e; n && n.nodeType === 1 && n !== document.documentElement; n = n.parentElement) {
      if (n.id && document.querySelectorAll('#' + CSS.escape(n.id)).length === 1) { path.unshift('#' + CSS.escape(n.id)); break; }
      let i = 1;
      for (let s = n.previousElementSibling; s; s = s.previousElementSibling) if (s.tagName === n.tagName) i++;
      path.unshift(n.tagName.toLowerCase() + ':nth-of-type(' + i + ')');
    }
    return path.join(' > ');
  };
  const out = [];
  const q = 'button, a[href], input, select, textarea, label, [role=button], [role=switch], [role=tab], [role=checkbox], [onclick], [tabindex]';
  for (const e of document.querySelectorAll(q)) {
    const r = e.getBoundingClientRect();
    if (!r.width || !r.height || getComputedStyle(e).visibility === 'hidden') continue;
    const text = (e.innerText || e.value || e.getAttribute('aria-label') || e.title || '').trim().replace(/\s+/g, ' ').slice(0, 60);
    out.push({ selector: sel(e), tag: e.tagName.toLowerCase(), text });
    if (out.length >= 60) break;
  }
  return out;
})()"#;

/// A selector's box inside the popup, `[x, y, w, h]`, or null when it is not there.
pub fn box_js(selector: &str) -> String {
    let sel = serde_json::to_string(selector).unwrap_or_default();
    format!(
        r#"(() => {{
  const e = document.querySelector({sel});
  if (!e) return null;
  const r = e.getBoundingClientRect();
  if (!r.width || !r.height) return null;
  return [r.left, r.top, r.width, r.height];
}})()"#
    )
}

/// A fingerprint of the popup's picture, to skip pushing a frame the page already shows.
pub fn fingerprint(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_chromes_letters_over_the_path_or_the_key() {
        // The shape of Chrome's IDs; the Dark Reader take checks the value against the ID
        // Chrome itself reports for the extension's service worker.
        let id = extension_id(Path::new("/tmp/x"), &Value::Null);
        assert_eq!(id.len(), 32);
        assert!(id.chars().all(|c| ('a'..='p').contains(&c)), "{id}");
        // The key, when there is one, wins over the path.
        let keyed = serde_json::json!({ "key": "AAAA" });
        assert_ne!(extension_id(Path::new("/tmp/x"), &keyed), id);
        assert_eq!(
            extension_id(Path::new("/tmp/x"), &keyed),
            extension_id(Path::new("/elsewhere"), &keyed)
        );
    }

    #[test]
    fn a_popup_is_found_by_name_folder_or_alone() {
        let root = std::env::temp_dir().join(format!("kaviri-popup-test-{}", std::process::id()));
        let a = root.join("dark");
        let b = root.join("notes");
        std::fs::create_dir_all(a.join("_locales/en")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(
            a.join("manifest.json"),
            r#"{"name":"__MSG_extName__","default_locale":"en","action":{"default_popup":"/ui/popup.html"}}"#,
        )
        .unwrap();
        std::fs::write(
            a.join("_locales/en/messages.json"),
            r#"{"extname":{"message":"Night Shade"}}"#,
        )
        .unwrap();
        std::fs::write(b.join("manifest.json"), r#"{"name":"Notes"}"#).unwrap();

        let one = pick(std::slice::from_ref(&a), None).unwrap();
        assert_eq!(one.name, "Night Shade");
        assert_eq!(one.popup.as_deref(), Some("ui/popup.html"));

        let both = [a.clone(), b.clone()];
        assert_eq!(pick(&both, Some("night")).unwrap().name, "Night Shade");
        assert_eq!(pick(&both, Some("notes")).unwrap().popup, None);
        assert!(pick(&both, None).unwrap_err().contains("more than one"));
        assert!(pick(&both, Some("zzz"))
            .unwrap_err()
            .contains("Night Shade, Notes"));
        assert!(pick(&[], None).unwrap_err().contains("--extension"));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
