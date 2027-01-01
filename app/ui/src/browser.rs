//! The browser's side of the apps: the address and the page's title and
//! accent, today's date, small notes kept on the device, the clipboard,
//! and pictures picked from the phone (shrunk before they are sent).

use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = "
// Put `text` on the clipboard: the clipboard API where the page may use
// it, and a selected, hidden text box where it may not.
export function copy_text(text) {
  const by_hand = () => {
    const box = document.createElement('textarea');
    box.value = text;
    box.setAttribute('readonly', '');
    box.style.position = 'fixed';
    box.style.opacity = '0';
    document.body.appendChild(box);
    box.select();
    try { document.execCommand('copy'); } catch (_) {}
    box.remove();
  };
  if (navigator.clipboard && window.isSecureContext) {
    navigator.clipboard.writeText(text).catch(by_hand);
  } else {
    by_hand();
  }
}
export function local_today() {
  const d = new Date();
  const two = (n) => String(n).padStart(2, '0');
  return d.getFullYear() + '-' + two(d.getMonth() + 1) + '-' + two(d.getDate());
}
// The file chosen in `input`, drawn no larger than `max` pixels a side and
// sent as a JPEG: phone photos are 5-12 MB, far more than a scan sheet or a
// progress picture needs. Resolves to JSON {mime, data} (base64), or '' when
// nothing was chosen.
export function picked_picture(input, max) {
  return new Promise((resolve, reject) => {
    const file = input.files && input.files[0];
    if (!file) return resolve('');
    const reader = new FileReader();
    reader.onerror = () => reject('The picture could not be read.');
    reader.onload = () => {
      const img = new Image();
      img.onerror = () => reject('That file is not a picture this browser can open.');
      img.onload = () => {
        const scale = Math.min(1, max / Math.max(img.width, img.height));
        const canvas = document.createElement('canvas');
        canvas.width = Math.round(img.width * scale);
        canvas.height = Math.round(img.height * scale);
        const ctx = canvas.getContext('2d');
        ctx.fillStyle = '#fff';
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
        const url = canvas.toDataURL('image/jpeg', 0.88);
        resolve(JSON.stringify({ mime: 'image/jpeg', data: url.slice(url.indexOf(',') + 1) }));
      };
      img.src = reader.result;
    };
    reader.readAsDataURL(file);
  });
}
export function local_hour() { return new Date().getHours(); }
export function local_minutes() { const d = new Date(); return d.getHours() * 60 + d.getMinutes(); }
// An RFC 3339 time on this device's clock, `YYYY-MM-DDTHH:MM`; empty when
// it cannot be read.
export function local_moment(at) {
  const d = new Date(at);
  if (isNaN(d)) return '';
  const p = (n) => String(n).padStart(2, '0');
  return d.getFullYear() + '-' + p(d.getMonth() + 1) + '-' + p(d.getDate())
    + 'T' + p(d.getHours()) + ':' + p(d.getMinutes());
}
// A small note kept on this device (what was already said today); '' when
// there is none or the browser keeps nothing.
export function remembered(key) {
  try { return localStorage.getItem(key) || ''; } catch (_) { return ''; }
}
export function remember(key, value) {
  try { localStorage.setItem(key, value); } catch (_) {}
}
// A note kept only while this window is open: a reload keeps it, closing
// the app (or the browser tab) forgets it.
// The second side of a split shares this storage, so it keeps its own.
const side = new URLSearchParams(location.search);
const sideScope = side.get('pane') === 'side' ? 'side:' : '';
export function side_page() { return sideScope ? (side.get('page') || '') : undefined; }
export function set_split(state) {
  const root = document.documentElement;
  if ((root.dataset.split || '') === state) return;
  if (state) root.dataset.split = state;
  else delete root.dataset.split;
  // The page's room changed, as when the window does.
  window.dispatchEvent(new Event('resize'));
}
export function split_open() { return !!document.documentElement.dataset.split; }
// Set while a page or the divider is dragged: the frame must not take the
// pointer, and nothing should be selected.
export function set_carrying(what) {
  if (what) {
    document.documentElement.dataset.carrying = what;
    window.getSelection()?.removeAllRanges();
  } else delete document.documentElement.dataset.carrying;
}
// The left edge of the first side, where the second begins (or would), and
// the right edge of both; empty below `lg`, where there is no second side.
export function split_edges() {
  const main = document.querySelector('[data-split-main]');
  if (!main || window.innerWidth < 1024) return new Float64Array(0);
  const a = main.getBoundingClientRect();
  const b = document.querySelector('.split-pane')?.getBoundingClientRect();
  return Float64Array.of(a.left, b ? b.left : a.left + a.width / 2, b ? b.right : a.right);
}
export function split_width() {
  return Math.round(document.querySelector('.split-pane')?.getBoundingClientRect().width || 0);
}
// What the two sides have between them.
export function split_room() {
  const main = document.querySelector('[data-split-main]');
  return Math.round((main?.getBoundingClientRect().width || 0) + split_width());
}
export function window_width() { return window.innerWidth; }
export function session_get(key) {
  try { return sessionStorage.getItem(sideScope + key) || ''; } catch (_) { return ''; }
}
export function session_set(key, value) {
  try { sessionStorage.setItem(sideScope + key, value); } catch (_) {}
}
export function clear_input(input) { input.value = ''; }
// Where this page is served from: the address the phone's health app posts to.
export function origin() { return location.origin; }
export function set_accent(name) { document.documentElement.dataset.accent = name; }
// Light, dark, or as the system is; kept on this device. Every window of the
// app follows, the second side of a split too.
const night = matchMedia('(prefers-color-scheme: dark)');
export function look() { return remembered('look') || 'light'; }
export function show_look() {
  const wanted = look();
  const dark = wanted === 'dark' || (wanted === 'system' && night.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  document.querySelector('meta[name=theme-color]')?.setAttribute('content', dark ? '#0b0c0e' : '#eff0f3');
}
export function set_look(wanted) { remember('look', wanted); show_look(); }
export function follow_look() {
  show_look();
  night.addEventListener('change', show_look);
  window.addEventListener('storage', (e) => { if (e.key === 'look') show_look(); });
}
export function set_title(title) { document.title = title; }
export function host_name() { return location.hostname; }
// Leave for `address` in this tab (a sign-in that comes back here).
export function go_to(address) { location.href = address; }
export function hash() { return location.hash; }
// The page scrolls inside the app's surface, not the window.
export function scroll_to_top() {
  // An app kept for its open panel is drawn too, hidden.
  const page = [...document.querySelectorAll('.app-surface')].find((p) => p.offsetParent !== null);
  if (page) page.scrollTo({ top: 0 });
}
// Bring the element `id` to the top of the page, once it is drawn.
export function scroll_into_view(id) {
  requestAnimationFrame(() => {
    const el = document.getElementById(id);
    if (el) el.scrollIntoView({ behavior: 'smooth', block: 'start' });
  });
}
// The `data-hit` of the part of a drawing an event landed on; '' when it
// landed on none.
export function hit_of(event) {
  const target = event.target;
  const part = target && target.closest ? target.closest('[data-hit]') : null;
  return part ? part.getAttribute('data-hit') : '';
}
// After a drawing is redrawn, put the keyboard back on the part `hit`
// inside the element `id`.
export function focus_hit(id, hit) {
  requestAnimationFrame(() => {
    const root = document.getElementById(id);
    const part = root && root.querySelector('[data-hit=' + JSON.stringify(hit) + ']');
    if (part) part.focus({ preventScroll: true });
  });
}
export function watch_width(element, report) {
  const seen = new ResizeObserver((entries) => report(entries[0].contentRect.width));
  seen.observe(element);
  return seen;
}
export function watch_height(element, report) {
  const seen = new ResizeObserver(() => report(element.offsetHeight));
  seen.observe(element);
  return seen;
}
export function set_hash(value) {
  if (location.hash === value || (!value && !location.hash)) return;
  history.pushState(null, '', value || location.pathname + location.search);
}
")]
extern "C" {
    /// Today on this device, `YYYY-MM-DD`.
    pub fn local_today() -> String;
    /// The hour on this device's clock, 0 to 23.
    pub fn local_hour() -> u8;
    /// The minutes since midnight on this device's clock.
    pub fn local_minutes() -> u32;
    /// An RFC 3339 time on this device's clock, `YYYY-MM-DDTHH:MM`; empty
    /// when it cannot be read.
    pub fn local_moment(at: &str) -> String;
    #[wasm_bindgen(catch)]
    pub async fn picked_picture(
        input: &web_sys::HtmlInputElement,
        max: u32,
    ) -> Result<JsValue, JsValue>;
    pub fn clear_input(input: &web_sys::HtmlInputElement);
    /// What [`remember`] kept under `key` on this device; empty when nothing.
    pub fn remembered(key: &str) -> String;
    pub fn remember(key: &str, value: &str);
    /// What [`session_set`] kept under `key` while this window is open;
    /// empty when nothing.
    pub fn session_get(key: &str) -> String;
    pub fn session_set(key: &str, value: &str);
    /// The page asked of this window when it is the second side of a split.
    pub fn side_page() -> Option<String>;
    /// `open` or empty: styles read it as `data-split`.
    pub fn set_split(state: &str);
    pub fn split_open() -> bool;
    /// `page`, `divider` or empty: styles read it as `data-carrying`.
    pub fn set_carrying(what: &str);
    pub fn split_edges() -> Vec<f64>;
    pub fn split_width() -> i32;
    pub fn split_room() -> i32;
    pub fn window_width() -> i32;
    pub fn origin() -> String;
    pub fn copy_text(text: &str);
    pub fn set_accent(name: &str);
    /// `light`, `dark` or `system`: what the owner chose on this device.
    pub fn look() -> String;
    pub fn set_look(wanted: &str);
    /// Show the chosen look, now and whenever it or the system changes.
    pub fn follow_look();
    pub fn set_title(title: &str);
    pub fn host_name() -> String;
    /// Open `address` in this tab.
    pub fn go_to(address: &str);
    pub fn hash() -> String;
    pub fn set_hash(value: &str);
    fn watch_width(element: &web_sys::Element, report: &Closure<dyn FnMut(f64)>) -> JsValue;
    fn watch_height(element: &web_sys::Element, report: &Closure<dyn FnMut(f64)>) -> JsValue;
    pub fn scroll_to_top();
    pub fn scroll_into_view(id: &str);
    /// The `data-hit` under a click or key press on a drawing; empty for none.
    pub fn hit_of(event: &web_sys::Event) -> String;
    pub fn focus_hit(id: &str, hit: &str);
}

/// Tells `report` the width (or height) of an element now and after every change, until
/// dropped.
pub struct SizeWatch {
    observer: JsValue,
    _report: Closure<dyn FnMut(f64)>,
}

impl SizeWatch {
    pub fn width(element: &web_sys::Element, report: impl FnMut(f64) + 'static) -> Self {
        let report = Closure::new(report);
        Self {
            observer: watch_width(element, &report),
            _report: report,
        }
    }

    pub fn height(element: &web_sys::Element, report: impl FnMut(f64) + 'static) -> Self {
        let report = Closure::new(report);
        Self {
            observer: watch_height(element, &report),
            _report: report,
        }
    }
}

impl Drop for SizeWatch {
    fn drop(&mut self) {
        if let Ok(stop) = js_sys::Reflect::get(&self.observer, &"disconnect".into())
            && let Ok(stop) = wasm_bindgen::JsCast::dyn_into::<js_sys::Function>(stop)
        {
            let _ = stop.call0(&self.observer);
        }
    }
}

/// A rejected promise's reason as text.
pub fn reason(error: &JsValue) -> String {
    error
        .as_string()
        .unwrap_or_else(|| "Something went wrong in the browser.".to_owned())
}

/// Keeps the choice in `chosen` (one of `all`) across a reload of the page,
/// until the app is closed: the kept choice is put back now, and every
/// later choice is kept under `key`.
pub fn keep_choice<T>(key: &'static str, chosen: leptos::prelude::RwSignal<T>, all: &'static [T])
where
    T: Copy + PartialEq + Send + Sync + 'static,
{
    use leptos::prelude::*;
    if let Some(kept) = session_get(key)
        .parse::<usize>()
        .ok()
        .and_then(|i| all.get(i))
    {
        chosen.set(*kept);
    }
    Effect::new(move |_| {
        let now = chosen.get();
        if let Some(i) = all.iter().position(|t| *t == now) {
            session_set(key, &i.to_string());
        }
    });
}
