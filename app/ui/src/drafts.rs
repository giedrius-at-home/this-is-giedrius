//! What is typed in a field outlives a reload of the page, until the app (or
//! the browser tab) is closed: every text box, text area, choice and tick is
//! kept in `sessionStorage`, which a reload keeps and closing forgets.
//!
//! It works below Leptos, on the page itself, so no screen has to opt in. A
//! field is known by the app's address and its place in the page. When a field
//! is drawn and something was kept for it, the kept value is put back and an
//! `input` event (and `change` for a choice or a tick) is sent, so the
//! screen's own handlers take it as if it had been typed. Choices and ticks
//! outside a form often act at once, so they are not put back. A screen that empties or sets a field itself (a
//! form cleared after saving) is followed too, so a saved form does not come
//! back after a reload. Passwords, files and fields marked `data-no-draft`
//! are never kept.

use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
const PREFIX = 'draft:';
// Set while a kept value is being put back, so that is not kept again.
let restoring = false;
// The fields already matched with what was kept for them.
const seen = new WeakSet();

function eligible(el) {
  if (!(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement)) return false;
  if (el.closest('[data-no-draft]')) return false;
  if (el instanceof HTMLInputElement) {
    const t = (el.type || 'text').toLowerCase();
    if (['password', 'file', 'hidden', 'submit', 'button', 'reset', 'image'].includes(t)) return false;
  }
  return true;
}

function ticks(el) {
  return el instanceof HTMLInputElement && (el.type === 'checkbox' || el.type === 'radio');
}

// The app's address plus the field's place among the page's elements and
// what it says about itself.
function keyOf(el) {
  const path = [];
  let node = el;
  while (node && node !== document.body && node.parentElement) {
    const parent = node.parentElement;
    path.push(node.tagName.toLowerCase() + Array.prototype.indexOf.call(parent.children, node));
    node = parent;
  }
  const about = [el.getAttribute('type') || '', el.name || '', el.id || '',
    el.getAttribute('placeholder') || '', el.getAttribute('aria-label') || ''].join('|');
  return PREFIX + (location.search.includes('pane=side') ? 'side:' : '') + location.hash + '#' + path.reverse().join('/') + '#' + about;
}

function valueOf(el) {
  return ticks(el) ? (el.checked ? '1' : '0') : el.value;
}

function save(el) {
  if (restoring || !el.isConnected || !seen.has(el) || !eligible(el)) return;
  try { sessionStorage.setItem(keyOf(el), valueOf(el)); } catch (_) {}
}

// A choice or a tick may act at once (a select that saves when picked), so
// those are put back only inside a form, where nothing is sent until it is.
function restorable(el) {
  return !(el instanceof HTMLSelectElement || ticks(el)) || el.closest('form') !== null;
}

function restore(el) {
  if (seen.has(el) || !eligible(el) || !el.isConnected) return;
  if (!restorable(el)) { seen.add(el); return; }
  let kept = null;
  try { kept = sessionStorage.getItem(keyOf(el)); } catch (_) {}
  if (kept === null || kept === valueOf(el)) { seen.add(el); return; }
  restoring = true;
  try {
    if (ticks(el)) el.checked = kept === '1'; else el.value = kept;
  } finally { restoring = false; }
  // A choice whose options are not drawn yet: try again when they are.
  if (valueOf(el) !== kept) return;
  seen.add(el);
  // The screen's handlers read the field: tell them, outside the guard, so
  // what they set back is kept. A text box gets `input` only: its `change`
  // may act (fill other fields from it).
  el.dispatchEvent(new Event('input', { bubbles: true }));
  if (el instanceof HTMLSelectElement || ticks(el)) {
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }
}

function scan(root) {
  if (!(root instanceof Element)) return;
  if (root instanceof HTMLOptionElement || root instanceof HTMLOptGroupElement) {
    const select = root.closest('select');
    if (select) restore(select);
    return;
  }
  if (eligible(root)) restore(root);
  root.querySelectorAll('input, textarea, select').forEach(restore);
}

// Follow a screen setting a field itself (`prop:value`), as well as typing.
function follow(proto, prop) {
  const d = Object.getOwnPropertyDescriptor(proto, prop);
  if (!d || !d.set) return;
  Object.defineProperty(proto, prop, {
    configurable: true,
    enumerable: d.enumerable,
    get: d.get,
    set(v) { d.set.call(this, v); save(this); },
  });
}

export function keep() {
  if (window.__draftsKept) return;
  window.__draftsKept = true;
  follow(HTMLInputElement.prototype, 'value');
  follow(HTMLInputElement.prototype, 'checked');
  follow(HTMLTextAreaElement.prototype, 'value');
  follow(HTMLSelectElement.prototype, 'value');
  const typed = (e) => {
    const el = e.target;
    if (el instanceof Element && eligible(el)) {
      seen.add(el);
      save(el);
      // A radio's group: the others were unticked without an event.
      if (el instanceof HTMLInputElement && el.type === 'radio' && el.name) {
        document.querySelectorAll('input[type=radio][name="' + CSS.escape(el.name) + '"]').forEach((r) => { if (r !== el) { seen.add(r); save(r); } });
      }
    }
  };
  document.addEventListener('input', typed, true);
  document.addEventListener('change', typed, true);
  // Fields are drawn after the screen's data arrives: match each as it comes.
  // A microtask later, so the screen has set its own value first.
  new MutationObserver((records) => {
    const added = [];
    for (const r of records) r.addedNodes.forEach((n) => added.push(n));
    if (added.length) queueMicrotask(() => added.forEach(scan));
  }).observe(document.documentElement, { childList: true, subtree: true });
  scan(document.body);
}
"#)]
extern "C" {
    /// Starts keeping every field's draft for this window's life.
    pub fn keep();
}
