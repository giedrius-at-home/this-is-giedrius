//! Bridge to the Tauri commands, plus a loader that keeps the previous result
//! on screen while a new one is fetched.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = "
// The second side of a split is a frame: the app window's bridge is its parent's.
function tauri() {
  if (window.__TAURI__) return window.__TAURI__;
  try { return window.parent.__TAURI__; } catch (_) { return undefined; }
}
export function in_tauri() { return !!tauri()?.core; }
export async function tauri_invoke(cmd, args) { return await tauri().core.invoke(cmd, args); }
// The sides of a split tell each other that something changed, only after the
// owner did something here: reading again because of the other side stays
// quiet, so the two cannot keep each other reading.
let touched = false;
for (const kind of ['pointerdown', 'keydown']) window.addEventListener(kind, () => { touched = true; }, true);
window.addEventListener('message', (e) => {
  if (e.origin !== location.origin || e.data !== 'side-changed') return;
  touched = false;
  window.dispatchEvent(new Event('side-changed'));
});
export function changed() {
  if (!touched) return;
  if (window.parent !== window) window.parent.postMessage('side-changed', '/');
  for (let i = 0; i < window.frames.length; i++) window.frames[i].postMessage('side-changed', '/');
}
export async function dev_invoke(cmd, args) {
  let r;
  try {
    r = await fetch('/invoke/' + cmd, { method: 'POST', body: JSON.stringify(args) });
  } catch (e) {
    // No answer at all (not a refusal): the connection or the server is down.
    connectionLost();
    throw e;
  }
  const body = await r.json();
  if (!r.ok) throw body;
  return body;
}
// Disclosures the owner opened stay open when a reload re-renders them. A
// disclosure is known by its summary text and its position among those with
// the same text.
const openDetails = new Set();
function detailsKey(el) {
  const summary = el.querySelector(':scope > summary');
  const text = summary ? summary.textContent.trim() : '';
  const same = [...document.querySelectorAll('details')].filter((d) => {
    const s = d.querySelector(':scope > summary');
    return (s ? s.textContent.trim() : '') === text;
  });
  return text + '#' + same.indexOf(el);
}
export function keep_details_open() {
  document.addEventListener('toggle', (e) => {
    if (!(e.target instanceof HTMLDetailsElement)) return;
    const key = detailsKey(e.target);
    if (e.target.open) openDetails.add(key); else openDetails.delete(key);
  }, true);
  new MutationObserver(() => {
    if (!openDetails.size) return;
    for (const d of document.querySelectorAll('details:not([open])')) {
      if (openDetails.has(detailsKey(d))) d.open = true;
    }
  }).observe(document.body, { childList: true, subtree: true });
}
// When the connection drops and comes back, reload the page so every screen
// is read afresh (the open page and typed drafts survive a reload). Down is
// the browser going offline, or a request to the server getting no answer.
// In a browser the server is then asked every few seconds; the first answer
// that is not a server error reloads. The app window reads its data through
// the backend, so there the browser coming back online is enough.
let connectionDown = false;
let connectionTimer = null;
function connectionBack() {
  if (!connectionDown) return;
  connectionDown = false;
  clearInterval(connectionTimer);
  location.reload();
}
function connectionCheck() {
  if (!connectionDown || !navigator.onLine) return;
  if (in_tauri()) return connectionBack();
  fetch(location.pathname, { method: 'HEAD', cache: 'no-store', credentials: 'same-origin' })
    .then((r) => { if (r.status < 500) connectionBack(); })
    .catch(() => {});
}
function connectionLost() {
  if (connectionDown) return;
  connectionDown = true;
  connectionTimer = setInterval(connectionCheck, 5000);
}
export function watch_connection() {
  window.addEventListener('offline', connectionLost);
  window.addEventListener('online', connectionCheck);
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') connectionCheck();
  });
}
export function listen(event, callback) {
  tauri()?.event?.listen(event, () => callback());
}
")]
extern "C" {
    fn in_tauri() -> bool;
    /// Tell the other side of a split to read again.
    fn changed();
    /// Keep open `<details>` open across re-renders (see the JS above).
    pub fn keep_details_open();
    /// Reload the page once the connection comes back after dropping.
    pub fn watch_connection();
    /// Run `callback` whenever the backend emits `event` (no-op in a browser).
    pub fn listen(event: &str, callback: &Closure<dyn FnMut()>);
    #[wasm_bindgen(catch)]
    async fn tauri_invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
    /// Development only: the loopback `finance-devserver`, used when the UI is
    /// opened in a plain browser instead of the app window.
    #[wasm_bindgen(catch)]
    async fn dev_invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

/// Running inside the app window (not the development browser).
pub fn in_app() -> bool {
    in_tauri()
}

/// Call a Tauri command. Errors are the short strings the backend returns.
/// The other side of a split reads again after it; [`load`] and
/// [`read`] are for reads that need not.
pub async fn invoke<T: DeserializeOwned>(cmd: &str, args: &impl Serialize) -> Result<T, String> {
    let answer = read(cmd, args).await;
    if answer.is_ok() {
        changed();
    }
    answer
}

/// Call a command that only reads, once.
pub async fn read<T: DeserializeOwned>(cmd: &str, args: &impl Serialize) -> Result<T, String> {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    let args = args.serialize(&serializer).map_err(|e| e.to_string())?;
    let result = if in_tauri() {
        tauri_invoke(cmd, args).await
    } else {
        dev_invoke(cmd, args).await
    };
    match result {
        Ok(value) => serde_wasm_bindgen::from_value(value).map_err(|e| e.to_string()),
        Err(err) => Err(err
            .as_string()
            .or_else(|| {
                err.dyn_ref::<js_sys::Error>()
                    .map(|e| String::from(e.message()))
            })
            .unwrap_or_else(|| "unknown-error".to_owned())),
    }
}

/// Run a write: on success `done` gets the answer and `revision` is bumped
/// so screens reload; a refusal shows in `error`.
pub fn send<T: DeserializeOwned + 'static>(
    cmd: &'static str,
    args: impl Serialize + 'static,
    revision: RwSignal<u32>,
    error: RwSignal<Option<String>>,
    done: impl FnOnce(T) + 'static,
) {
    spawn_local(async move {
        match invoke::<T>(cmd, &args).await {
            Ok(value) => {
                error.try_set(None);
                done(value);
                revision.try_update(|n| *n += 1);
            }
            Err(why) => {
                error.try_set(Some(why));
            }
        }
    });
}

#[derive(Serialize)]
pub struct NoArgs {}

/// The latest result of a command whose arguments are reactive.
#[derive(Debug)]
pub struct Loaded<T: Send + Sync + 'static> {
    pub data: ReadSignal<Option<Result<T, String>>>,
    pub loading: ReadSignal<bool>,
}

impl<T: Send + Sync + 'static> Clone for Loaded<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: Send + Sync + 'static> Copy for Loaded<T> {}

/// Re-run `cmd` whenever a signal read inside `args` changes. Results of
/// superseded calls are dropped, and the old data stays until the new arrives.
pub fn load<T, A>(cmd: &'static str, args: impl Fn() -> A + 'static) -> Loaded<T>
where
    T: DeserializeOwned + Send + Sync + 'static,
    A: Serialize + 'static,
{
    let (data, set_data) = signal(None);
    let (loading, set_loading) = signal(true);
    let generation = StoredValue::new(0_u64);
    Effect::new(move |_| {
        let args = args();
        generation.update_value(|g| *g += 1);
        let mine = generation.get_value();
        set_loading.set(true);
        spawn_local(async move {
            let result = read::<T>(cmd, &args).await;
            // None: what asked is gone (its panel was removed, or the screen was left).
            if generation.try_get_value() == Some(mine) {
                set_data.set(Some(result));
                set_loading.set(false);
            }
        });
    });
    Loaded { data, loading }
}
