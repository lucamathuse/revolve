"use strict";

const G = {
  add: 0xE710, delete: 0xE74D, more: 0xE712, chevronDown: 0xE70D, chevronUp: 0xE70E, title: 0xE7C3, keyboard: 0xE765, mouse: 0xE962,
  settings: 0xE713, info: 0xE946, error: 0xE783, warning: 0xE7BA, back: 0xE72B, forward: 0xE72A,
  power: 0xE7E8, document: 0xE8A5, edit: 0xE70F, label: 0xE8EC, action: 0xE945, apps: 0xE71D, folder: 0xE8B7, block: 0xF140,
  reset: 0xE777, clear: 0xE711, swap: 0xE8AB, admin: 0xEA18, view: 0xE890, size: 0xE740, text: 0xE8D2,
  feedback: 0xED15, log: 0xE9F9, rotate: 0xE7AD, link: 0xE8A7, gesture: 0xE7C9, timer: 0xE916,
};
const MAX_SLICES = 12;
const MOUSE_BUTTONS = ["middle", "x1", "x2", "back", "forward", "mbutton"];

const state = {
  model: null,
  problem: null,
  icons: [],
  autostart: false,
  configPath: "",
  logPath: "",
  version: "",
  elevated: false,
  page: "rings",
  ring: 0,
  slice: 0,
  expanded: new Set(),
  saveError: null,
};

const waiting = new Map();
let nextId = 1;

function send(message) {
  window.chrome.webview.postMessage(message);
}

function ask(message) {
  const id = nextId++;
  return new Promise((resolve) => {
    waiting.set(id, resolve);
    send({ ...message, id });
  });
}

window.chrome.webview.addEventListener("message", (event) => {
  const message = event.data;
  if (message.id && waiting.has(message.id)) {
    waiting.get(message.id)(message);
    waiting.delete(message.id);
    return;
  }
  switch (message.type) {
    case "init":
      applyTheme(message.theme);
      state.model = message.model;
      state.problem = message.problem;
      state.icons = sortIcons(message.icons);
      state.autostart = message.autostart;
      state.configPath = message.configPath;
      state.logPath = message.logPath || "";
      state.version = message.version;
      state.elevated = !!message.elevated;
      ensureBasics();
      renderNav();
      render();
      break;
    case "theme":
      applyTheme(message);
      refreshPreview();
      break;
    case "saved":
      state.saveError = message.ok ? null : message.error;
      renderInfobar();
      break;
    case "autostart":
      state.autostart = message.on;
      break;
  }
});

function applyTheme(theme) {
  document.body.classList.toggle("light", !theme.dark);
  const [light3, light2, , , dark1, dark2] = theme.accent;
  const root = document.documentElement.style;
  root.setProperty("--accent-fill", theme.dark ? light2 : dark1);
  root.setProperty("--accent-text", theme.dark ? light3 : dark2);
  root.setProperty("--on-accent", theme.dark ? "#000000" : "#ffffff");
}

function sortIcons(codes) {
  return [...codes].sort((a, b) => (ICON_NAMES[a] ? 0 : 1) - (ICON_NAMES[b] ? 0 : 1) || a - b);
}

function ensureBasics() {
  const model = state.model;
  if (!model.rings.length) model.rings.push({ name: "default", slices: [{ label: "New slice", icon: "E734" }] });
  if (!model.triggers.length) model.triggers.push({ mouse: "X2", ring: model.rings[0].name, tap: "passthrough" });
}

let saveTimer = 0;

function changed() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => send({ type: "save", model: cleanModel() }), 350);
  refreshPreview();
}

function cleanModel() {
  const model = JSON.parse(JSON.stringify(state.model));
  for (const ring of model.rings) {
    for (const slice of ring.slices) {
      for (const key of ["icon", "args"]) if (slice[key] === "") delete slice[key];
      if (slice.launch === undefined) delete slice.args;
      if (slice.run === undefined || !slice.console) delete slice.console;
      if (!slice.when) delete slice.when;
      if (slice.steps) {
        slice.steps = slice.steps.filter((step) => Object.values(step).some((v) => v !== "" && v != null));
        for (const step of slice.steps) for (const key of Object.keys(step)) if (step[key] === "") delete step[key];
      }
    }
    ring.apps = (ring.apps || []).map((a) => a.trim()).filter(Boolean);
    ring.titles = (ring.titles || []).map((t) => t.trim()).filter(Boolean);
    if (!ring.titles.length) delete ring.titles;
    if (!ring.apps.length && !ring.titles) delete ring.replaces;
  }
  for (const trigger of model.triggers) if (!trigger.mouse) delete trigger.tap;
  return model;
}

function h(tag, props, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props || {})) {
    if (value === false || value == null) continue;
    if (key === "class") el.className = value;
    else if (key.startsWith("on")) el.addEventListener(key.slice(2), value);
    else if (key === "value") el.value = value;
    else el.setAttribute(key, value === true ? "" : value);
  }
  for (const child of children.flat()) {
    if (child == null || child === false) continue;
    el.append(child instanceof Node ? child : document.createTextNode(child));
  }
  return el;
}

function glyph(code, cls = "") {
  return h("span", { class: `glyph ${cls}`, "aria-hidden": "true" }, String.fromCodePoint(code));
}

function button(label, { accent, icon, onclick, disabled, title } = {}) {
  return h("button", { class: `button${accent ? " accent" : ""}`, onclick, disabled, title }, icon && glyph(icon), label);
}

function iconButton(code, title, onclick, disabled = false) {
  return h("button", { class: "icon-button", title, "aria-label": title, onclick, disabled }, glyph(code));
}

function textbox(value, oninput, { placeholder, multiline, width, label } = {}) {
  const el = h(multiline ? "textarea" : "input", {
    class: "textbox",
    value: value ?? "",
    placeholder,
    spellcheck: "false",
    "aria-label": label || placeholder,
    oninput: (e) => oninput && oninput(e.target.value),
  });
  if (width) el.style.width = width;
  return el;
}

function toggle(on, onchange, label) {
  const el = h("button", { class: `toggle${on ? " on" : ""}`, role: "switch", "aria-checked": String(on), "aria-label": label },
    h("span", { class: "toggle-label" }, on ? "On" : "Off"), h("span", { class: "toggle-track" }));
  el.addEventListener("click", () => {
    on = !on;
    el.classList.toggle("on", on);
    el.setAttribute("aria-checked", String(on));
    el.firstChild.textContent = on ? "On" : "Off";
    onchange(on);
  });
  return el;
}

function combo(options, value, onchange, { width, label } = {}) {
  const current = options.find((o) => o.value === value) || options[0];
  const el = h("button", { class: "button combo", "aria-label": label, "aria-haspopup": "listbox" },
    h("span", { class: "combo-text" }, current ? current.label : ""), glyph(G.chevronDown));
  if (width) el.style.width = width;
  el.addEventListener("click", () =>
    openMenu(el, options.map((o) => ({ label: o.label, selected: o.value === value, run: () => onchange(o.value) })), el.offsetWidth));
  return el;
}

function card({ icon, header, description, control, iconElement, controlClass }) {
  return h("div", { class: "card" },
    iconElement || (icon != null && glyph(icon)),
    h("div", { class: "card-text" },
      h("span", { class: "card-header" }, header),
      description && h("span", { class: "card-description" }, description)),
    control && h("div", { class: `card-control${controlClass ? ` ${controlClass}` : ""}` }, control));
}

function keycaps(text, extra = "") {
  const chords = (text || "").trim().split(/\s+/).filter(Boolean);
  if (!chords.length) return h("span", { class: "keys" }, h("span", { class: "card-description" }, "Not set"));
  return h("span", { class: `keys${extra}` }, chords.flatMap((chord, i) => [
    i > 0 && h("span", { class: "keys-then" }, "then"),
    ...chord.split("+").map((p) => p.trim()).filter(Boolean).map((p) => h("span", { class: "keycap" }, p)),
  ]));
}

let openFlyout = null;

function showFlyout(anchor, content, minWidth, extraClass = "") {
  closeFlyout();
  const flyout = h("div", { class: `flyout ${extraClass}` }, content);
  if (minWidth) flyout.style.minWidth = `${minWidth}px`;
  document.body.append(flyout);
  const a = anchor.getBoundingClientRect();
  const f = flyout.getBoundingClientRect();
  const below = a.bottom + 4 + f.height <= window.innerHeight - 8;
  flyout.style.top = `${below ? a.bottom + 4 : Math.max(8, a.top - 4 - f.height)}px`;
  flyout.style.left = `${Math.min(Math.max(8, a.left), window.innerWidth - f.width - 8)}px`;
  openFlyout = { flyout, anchor };
  return flyout;
}

function closeFlyout() {
  if (openFlyout) {
    openFlyout.flyout.remove();
    openFlyout = null;
  }
}

document.addEventListener("mousedown", (e) => {
  if (openFlyout && !openFlyout.flyout.contains(e.target) && !openFlyout.anchor.contains(e.target)) closeFlyout();
}, true);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && openFlyout) {
    const anchor = openFlyout.anchor;
    closeFlyout();
    anchor.focus();
  }
});
window.addEventListener("blur", closeFlyout);
window.addEventListener("resize", closeFlyout);

function openMenu(anchor, items, minWidth) {
  if (openFlyout && openFlyout.anchor === anchor) return closeFlyout();
  const flyout = showFlyout(anchor, items.map((item) =>
    h("button", {
      class: `menu-item${item.selected ? " selected" : ""}`,
      disabled: item.disabled,
      onclick: () => { closeFlyout(); anchor.focus(); item.run(); },
    }, item.label)), minWidth);
  (flyout.querySelector(".selected") || flyout.querySelector(".menu-item:not(:disabled)"))?.focus();
  flyout.addEventListener("keydown", (e) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const entries = [...flyout.querySelectorAll(".menu-item:not(:disabled)")];
    const at = entries.indexOf(document.activeElement);
    entries[(at + (e.key === "ArrowDown" ? 1 : -1) + entries.length) % entries.length]?.focus();
  });
}

function dialog({ title, body, primary, check, cancel = true }) {
  return new Promise((resolve) => {
    const error = h("div", { class: "dialog-error" });
    const close = (result) => { smoke.remove(); resolve(result); };
    const confirm = () => {
      const problem = check ? check() : null;
      if (problem) error.textContent = problem;
      else close(true);
    };
    const smoke = h("div", { class: "smoke" },
      h("div", { class: "dialog", role: "dialog", "aria-modal": "true", "aria-label": title },
        h("div", { class: "dialog-body" }, h("h3", null, title), body, error),
        h("div", { class: "dialog-footer" }, button(primary, { accent: true, onclick: confirm }), cancel && button("Cancel", { onclick: () => close(false) }))));
    smoke.addEventListener("keydown", (e) => {
      if (e.key === "Escape") close(false);
      if (e.key === "Enter" && e.target.tagName !== "TEXTAREA") confirm();
    });
    document.body.append(smoke);
    (smoke.querySelector("input") || smoke.querySelector(".button.accent")).focus();
  });
}

function keyName(code) {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^Numpad\d$/.test(code)) return `Num${code.slice(6)}`;
  if (/^F\d{1,2}$/.test(code)) return code;
  const names = {
    Space: "Space", Enter: "Enter", NumpadEnter: "Enter", Tab: "Tab", Backspace: "Backspace", Delete: "Delete",
    Insert: "Insert", Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown", ArrowLeft: "Left",
    ArrowRight: "Right", ArrowUp: "Up", ArrowDown: "Down", PrintScreen: "PrintScreen", Pause: "Pause",
    ContextMenu: "Apps", Equal: "Plus", Minus: "Minus", Comma: "Comma", Period: "Period",
    MediaPlayPause: "MediaPlayPause", MediaTrackNext: "MediaNext", MediaTrackPrevious: "MediaPrev", MediaStop: "MediaStop",
    AudioVolumeUp: "VolumeUp", AudioVolumeDown: "VolumeDown", AudioVolumeMute: "VolumeMute",
    BrowserBack: "BrowserBack", BrowserForward: "BrowserForward", BrowserRefresh: "BrowserRefresh",
  };
  return names[code] || null;
}

function modifiersOf(e) {
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win"].filter(Boolean);
}

function shortcutDialog({ title, value, allowMouse, check }) {
  return new Promise((resolve) => {
    let candidate = null;
    let partial = false;
    const preview = h("div", { class: "shortcut-preview" });
    const problem = h("div", { class: "infobar caution shortcut-problem" });
    const save = button("Save", { accent: true, onclick: () => finish(candidate) });
    const reset = h("button", { class: "shortcut-link", onclick: () => { show(value, !!value); candidate = null; save.disabled = true; } },
      glyph(G.reset), "Reset");
    const clear = h("button", { class: "shortcut-link", onclick: () => show("", true) }, glyph(G.clear), "Clear");
    const show = (text, done) => {
      text = text || "";
      partial = !done;
      reset.disabled = text === (value || "");
      clear.disabled = !text;
      preview.replaceChildren(keycaps(text, done ? "" : " pending"));
      const issue = done && check ? check(text) : null;
      problem.replaceChildren(...(issue ? [glyph(G.warning), h("div", { class: "infobar-text" }, issue)] : []));
      problem.hidden = !issue;
      save.disabled = !done || !!issue;
      candidate = done && !issue && text !== (value || "") ? text : null;
      save.disabled = candidate === null;
    };

    const onKey = (e) => {
      const mods = modifiersOf(e);
      if (!mods.length && (e.key === "Tab" || e.key === "Enter")) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape" && !mods.length) return finish(null);
      const key = keyName(e.code);
      if (key) show([...mods, key].join("+"), true);
      else if (mods.length) show(mods.join("+"), false);
    };
    const onKeyUp = (e) => {
      if (partial && !modifiersOf(e).length) {
        show(value, !!value);
        candidate = null;
        save.disabled = true;
      }
    };
    const onMouse = (e) => {
      const name = { 1: "Middle", 3: "X1", 4: "X2" }[e.button];
      if (!allowMouse || !name) return;
      e.preventDefault();
      e.stopPropagation();
      show([...modifiersOf(e), name].join("+"), true);
    };
    const finish = (result) => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("mousedown", onMouse, true);
      send({ type: "hold", on: false });
      smoke.remove();
      resolve(result);
    };

    const smoke = h("div", { class: "smoke" },
      h("div", { class: "dialog shortcut-dialog", role: "dialog", "aria-modal": "true", "aria-label": title },
        h("div", { class: "dialog-body" },
          h("h3", null, title),
          h("p", { class: "dialog-text" }, allowMouse
            ? "Press a key combination or a mouse button (middle, back or forward) to change this."
            : "Press a key combination to change this shortcut."),
          preview,
          h("div", { class: "shortcut-links" }, reset, clear),
          problem),
        h("div", { class: "dialog-footer" }, save, button("Cancel", { onclick: () => finish(null) }))));
    document.body.append(smoke);
    show(value, !!value);
    candidate = null;
    save.disabled = true;
    send({ type: "hold", on: true });
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("mousedown", onMouse, true);
    save.focus();
  });
}

function shortcutControl(value, { title, allowMouse, check, onsave }) {
  const el = h("button", { class: "shortcut-button", "aria-label": `${title}: ${value || "not set"}. Edit` },
    keycaps(value), glyph(G.edit));
  el.addEventListener("click", async () => {
    const result = await shortcutDialog({ title, value, allowMouse, check });
    if (result != null) onsave(result);
  });
  return el;
}

window.addEventListener("mouseup", (e) => { if (e.button === 3 || e.button === 4) e.preventDefault(); });
window.addEventListener("contextmenu", (e) => { if (!e.target.closest("input, textarea")) e.preventDefault(); });

const PAGES = [
  { id: "rings", label: "Rings", icon: null },
  { id: "triggers", label: "Triggers", icon: G.mouse },
  { id: "general", label: "General", icon: G.settings, footer: true },
];

function ringSymbol(size = 16) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("width", size);
  svg.setAttribute("height", size);
  svg.setAttribute("viewBox", "-8 -8 16 16");
  svg.setAttribute("aria-hidden", "true");
  svg.innerHTML = '<circle r="6" fill="none" stroke="currentColor" stroke-width="1.25"/>' +
    '<path d="M -2.6 -4.3 A 5 5 0 0 1 2.6 -4.3" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round"/>';
  return svg;
}

function renderNav() {
  const nav = document.getElementById("nav");
  nav.replaceChildren(
    ...PAGES.map((p) => h("button", {
      class: `nav-item${state.page === p.id ? " selected" : ""}${p.footer ? " nav-footer" : ""}`,
      "aria-current": state.page === p.id ? "page" : false,
      title: p.label,
      onclick: () => { state.page = p.id; renderNav(); render(); },
    }, p.icon ? glyph(p.icon) : ringSymbol(16), h("span", { class: "nav-label" }, p.label))));
}

function render() {
  closeFlyout();
  const content = document.getElementById("content");
  const scroll = content.scrollTop;
  const page = h("div", { class: "page", id: `page-${state.page}` });
  if (state.problem) {
    page.append(h("h1", null, "Settings"), problemBar());
  } else {
    ({ rings: renderRings, triggers: renderTriggers, general: renderGeneral })[state.page](page);
  }
  content.replaceChildren(page);
  content.scrollTop = scroll;
  renderInfobar();
}

function problemBar() {
  return h("div", { class: "infobar caution" }, glyph(G.warning),
    h("div", { class: "infobar-text" },
      h("span", { class: "infobar-title" }, "Your config file has a problem"), state.problem),
    button("Open file", { onclick: () => send({ type: "openConfig" }) }));
}

function renderInfobar() {
  const page = document.querySelector(".page");
  if (!page) return;
  page.querySelector(".infobar.save")?.remove();
  if (!state.saveError) return;
  const bar = h("div", { class: "infobar save" }, glyph(G.error),
    h("div", { class: "infobar-text" }, h("span", { class: "infobar-title" }, "Not saved yet"), state.saveError));
  page.querySelector("h1").after(bar);
}

function currentRing() {
  state.ring = Math.min(state.ring, state.model.rings.length - 1);
  const ring = state.model.rings[state.ring];
  state.slice = Math.min(state.slice, ring.slices.length - 1);
  return ring;
}

function actionOf(slice) {
  return ACTION_KEYS.find((key) => slice[key] != null) || "none";
}

const ACTION_KEYS = ["keys", "text", "launch", "run", "window", "ring", "steps"];
const STEP_KINDS = [
  { value: "keys", label: "Press a shortcut" },
  { value: "text", label: "Type text" },
  { value: "launch", label: "Open" },
  { value: "run", label: "Run a command" },
  { value: "window", label: "Change the window" },
  { value: "wait", label: "Wait" },
];

function stepKind(step) {
  return STEP_KINDS.find((k) => step[k.value] != null)?.value || "keys";
}

function newStep(kind) {
  if (kind === "window") return { window: WINDOW_ACTIONS[0].value };
  if (kind === "wait") return { wait: 500 };
  return { [kind]: "" };
}
const WINDOW_ACTIONS = [
  { value: "minimize", label: "Minimize" },
  { value: "maximize", label: "Maximize or restore" },
  { value: "close", label: "Close" },
  { value: "topmost", label: "Keep on top (on/off)" },
  { value: "next-monitor", label: "Move to next monitor" },
];

function isFileIcon(icon) {
  return /[\\/.]/.test(icon || "");
}

function fileName(path) {
  return path.split(/[\\/]/).pop();
}

function renderRings(page) {
  const ring = currentRing();
  const rings = state.model.rings;
  page.append(h("h1", null, "Rings"));

  page.append(h("div", { class: "stack" },
    card({
      iconElement: ringSymbol(20),
      header: "Ring",
      description: `${ring.slices.length} of ${MAX_SLICES} slices`,
      controlClass: "ring-grid",
      control: [
        combo(rings.map((r, i) => ({ value: i, label: r.name })), state.ring, (i) => { state.ring = i; state.slice = 0; render(); }, { label: "Ring" }),
        button("New ring", { icon: G.add, onclick: newRing }),
        iconButtonMenu("More ring options", [
          { label: "Rename", run: renameRing },
          { label: "Export", run: exportRing },
          { label: "Import a ring", run: importRings },
          { label: "Delete", run: deleteRing, disabled: rings.length < 2 },
        ]),
      ],
    }),
    ...appCards(ring)));
  page.append(h("h2", null, "Slices"));

  const preview = h("img", {
    class: "preview",
    id: "preview",
    alt: "Preview of the ring",
    tabindex: "0",
    draggable: "false",
    onpointerdown: (e) => startDrag(e, ring),
    onpointermove: (e) => moveDrag(e, ring),
    onpointerup: (e) => endDrag(e, ring),
    onpointercancel: () => { drag = null; },
    onkeydown: (e) => {
      const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
      if (!step) return;
      e.preventDefault();
      selectSlice(ring, (state.slice + step + ring.slices.length) % ring.slices.length);
    },
  });
  if (lastPreview) preview.src = lastPreview;
  const previewPane = h("div", { class: "preview-pane" },
    preview,
    h("span", { class: "preview-caption" }, "Click a slice to edit it, drag it to move it"),
    button("Add slice", { icon: G.add, disabled: ring.slices.length >= MAX_SLICES, onclick: () => addSlice(ring) }));

  page.append(h("div", { class: "ring-layout" }, previewPane, sliceEditor(ring)));
  refreshPreview();
}

function runningAppsButton(onpick) {
  const el = button("Running apps", { icon: G.add, title: "Add one of the apps that are open right now" });
  el.addEventListener("click", async () => {
    const reply = await ask({ type: "runningApps" });
    const short = (title) => (title.length > 40 ? `${title.slice(0, 39)}…` : title);
    const items = reply.apps.map((app) => ({
      label: app.title ? `${app.name} · ${short(app.title)}` : app.name,
      run: () => onpick(app.name),
    }));
    openMenu(el, items.length ? items : [{ label: "No open apps found", disabled: true, run: () => {} }], 280);
  });
  return el;
}

function appCards(ring) {
  const others = state.model.rings.filter((r) => r !== ring);
  if (!others.length) return [];
  const fallback = (others.find((r) => r.name === "default") || others[0]).name;
  const replaces = card({ icon: G.swap, header: "Replaces", description: " ", controlClass: "ring-grid", control: combo(others.map((r) => ({ value: r.name, label: r.name })), ring.replaces || fallback, (v) => {
    ring.replaces = v;
    explain();
    changed();
  }, { label: "Replaces" }) });
  const explain = () => {
    const list = ring.apps || [];
    const titles = (ring.titles || []).filter(Boolean);
    replaces.hidden = !list.length && !titles.length;
    const names = list.length > 2 ? `${list[0]}, ${list[1]} or another app on the list` : list.join(" or ");
    const who = list.length ? names : "an app";
    const words = titles.length ? ` with ${titles.map((t) => `“${t}”`).join(" or ")} in its title` : "";
    replaces.querySelector(".card-description").textContent =
      `While ${who}${words} is in front, triggers that open “${ring.replaces || fallback}” open “${ring.name}” instead.`;
  };
  const keepReplaces = () => {
    if (((ring.apps || []).length || (ring.titles || []).length) && !others.some((r) => r.name === ring.replaces)) ring.replaces = fallback;
  };
  const setApps = (list) => {
    ring.apps = list;
    keepReplaces();
    explain();
    changed();
  };
  const titles = textbox((ring.titles || []).join(", "), (v) => {
    ring.titles = v.split(",").map((t) => t.trim()).filter(Boolean);
    keepReplaces();
    explain();
    changed();
  }, { placeholder: "YouTube, Gmail", label: "Window titles" });
  const apps = textbox((ring.apps || []).join(", "), (v) => setApps(v.split(",").map((a) => a.trim()).filter(Boolean)),
    { placeholder: "chrome.exe, msedge.exe", label: "Apps" });
  const pick = runningAppsButton((name) => {
    setApps([...new Set([...(ring.apps || []), name])]);
    apps.value = ring.apps.join(", ");
  });
  explain();
  return [
    card({ icon: G.apps, header: "Use in these apps", description: "This ring takes over while one of them is in front", controlClass: "ring-grid", control: [apps, pick] }),
    card({ icon: G.title, header: "Window titles", description: "Only while the window title contains one of these words", controlClass: "ring-grid", control: titles }),
    replaces,
  ];
}

function iconButtonMenu(title, items) {
  const el = iconButton(G.more, title, () => openMenu(el, items, 160));
  return el;
}

function sliceEditor(ring) {
  const slice = ring.slices[state.slice];
  const kind = actionOf(slice);
  const fileIcon = isFileIcon(slice.icon);
  const iconCode = fileIcon ? 0xE8B9 : parseInt(slice.icon || "E734", 16);

  const iconButtonEl = h("button", { class: "button", "aria-label": "Choose icon" },
    h("span", { class: "icon-preview" }, Number.isFinite(iconCode) ? String.fromCodePoint(iconCode) : ""),
    h("span", null, fileIcon ? fileName(slice.icon) : (slice.icon || "E734").toUpperCase()));
  iconButtonEl.addEventListener("click", () => openIconPicker(iconButtonEl, iconCode, (icon) => {
    slice.icon = typeof icon === "number" ? icon.toString(16).toUpperCase() : icon;
    changed();
    render();
  }));

  const actionCard = card({
    icon: G.action,
    header: "Action",
    control: combo([
      { value: "none", label: "Nothing yet" },
      { value: "keys", label: "Press a shortcut" },
      { value: "text", label: "Type text" },
      { value: "launch", label: "Open an app, file or website" },
      { value: "run", label: "Run a command" },
      { value: "window", label: "Change the window" },
      { value: "ring", label: "Open another ring" },
      { value: "steps", label: "Do several things" },
    ], kind, (value) => { setAction(slice, value, ring); changed(); render(); }, { width: "220px", label: "Action" }),
  });
  const rows = [];
  const cards = [
    card({ icon: G.label, header: "Label", control: textbox(slice.label, (v) => { slice.label = v; changed(); }, { label: "Label", width: "220px" }) }),
    card({ icon: iconCode, header: "Icon", control: iconButtonEl }),
  ];

  if (kind === "keys") {
    rows.push(card({ header: "Shortcut", control: shortcutControl(slice.keys, {
      title: "Shortcut",
      onsave: (value) => { slice.keys = value; changed(); refreshSliceEditor(ring); },
    }) }));
  } else if (kind === "text") {
    rows.push(card({ header: "Text to type", control: textbox(slice.text, (v) => { slice.text = v; changed(); }, { multiline: true, width: "260px", label: "Text to type" }) }));
  } else if (kind === "launch") {
    const input = textbox(slice.launch, (v) => { slice.launch = v; changed(); }, { placeholder: "notepad.exe or https://…", width: "200px", label: "What to open" });
    const browse = button("Browse", {
      onclick: async () => {
        const reply = await ask({ type: "browse" });
        if (reply.path) { slice.launch = reply.path; input.value = reply.path; changed(); }
      },
    });
    rows.push(card({ header: "Open", control: [input, browse] }));
    rows.push(card({ header: "Arguments", control: textbox(slice.args, (v) => { slice.args = v; changed(); }, { placeholder: "Optional", width: "200px", label: "Arguments" }) }));
    rows.push(adminCard(slice, "Windows asks for permission each time, unless Revolve itself runs as administrator"));
  } else if (kind === "run") {
    rows.push(card({ header: "Command", control: textbox(slice.run, (v) => { slice.run = v; changed(); }, { placeholder: "git pull", width: "260px", label: "Command" }) }));
    rows.push(card({ header: "Show the console window", control: toggle(!!slice.console, (on) => { slice.console = on; changed(); }, "Show the console window") }));
    rows.push(adminCard(slice, "Windows asks for permission each time, unless Revolve itself runs as administrator"));
  } else if (kind === "steps") {
    rows.push(...stepRows(slice, ring));
  } else if (kind === "window") {
    rows.push(card({ header: "What happens to the window in front", control: combo(WINDOW_ACTIONS, slice.window, (v) => { slice.window = v; changed(); }, { width: "220px", label: "Window action" }) }));
  } else if (kind === "ring") {
    const others = state.model.rings.filter((r) => r !== ring);
    rows.push(card({
      header: "Ring to open",
      description: others.length ? null : "Make another ring first.",
      control: others.length
        ? combo(others.map((r) => ({ value: r.name, label: r.name })), slice.ring, (v) => { slice.ring = v; changed(); }, { width: "200px", label: "Ring to open" })
        : button("New ring", { icon: G.add, onclick: newRing }),
    }));
  }

  cards.push(h("div", { class: `expander${rows.length ? "" : " collapsed"}` }, actionCard, h("div", { class: "expander-content" }, rows)));

  cards.push(card({
    icon: G.view,
    header: "Show",
    description: slice.when ? "Shows anyway when Revolve can't tell" : null,
    control: combo([
      { value: "", label: "Always" },
      { value: "selection", label: "Only when text is selected" },
      { value: "clipboard", label: "Only when there's something to paste" },
    ], slice.when || "", (v) => { if (v) slice.when = v; else delete slice.when; changed(); refreshSliceEditor(ring); }, { width: "260px", label: "Show" }),
  }));

  const count = ring.slices.length;
  cards.push(card({
    icon: G.rotate,
    header: "Position",
    description: `Slice ${state.slice + 1} of ${count}`,
    control: [
      iconButton(G.back, "Move counter-clockwise", () => moveSlice(ring, -1), count < 2),
      iconButton(G.forward, "Move clockwise", () => moveSlice(ring, 1), count < 2),
      button("Delete slice", { icon: G.delete, disabled: count < 2, onclick: () => deleteSlice(ring) }),
    ],
  }));

  return h("div", { class: "stack" }, cards);
}

function stepRows(slice, ring) {
  const steps = slice.steps;
  const redo = () => { changed(); refreshSliceEditor(ring); };
  const rows = steps.map((step, index) => {
    const kind = stepKind(step);
    let value;
    if (kind === "keys") {
      value = shortcutControl(step.keys, { title: "Shortcut", onsave: (v) => { step.keys = v; redo(); } });
    } else if (kind === "window") {
      value = combo(WINDOW_ACTIONS, step.window, (v) => { step.window = v; changed(); }, { width: "200px", label: "Window action" });
    } else if (kind === "wait") {
      const box = textbox(String(step.wait ?? 500), (v) => { step.wait = Math.min(60000, Math.max(0, parseInt(v, 10) || 0)); changed(); }, { width: "90px", label: "Milliseconds" });
      box.type = "number";
      box.min = "0";
      box.max = "60000";
      box.step = "100";
      value = h("span", { class: "step-wait" }, box, h("span", { class: "card-description" }, "ms"));
    } else {
      const placeholder = { text: "Text to type", launch: "notepad.exe or https://…", run: "git pull" }[kind];
      value = textbox(step[kind], (v) => { step[kind] = v; changed(); }, { width: "200px", placeholder, label: placeholder });
    }
    const move = (to) => { [steps[index], steps[to]] = [steps[to], steps[index]]; redo(); };
    return card({
      header: `${index + 1}`,
      controlClass: "step-control",
      control: [
        combo(STEP_KINDS, kind, (v) => { steps[index] = newStep(v); redo(); }, { width: "170px", label: `Step ${index + 1}` }),
        value,
        iconButton(G.chevronUp, "Move up", () => move(index - 1), index === 0),
        iconButton(G.chevronDown, "Move down", () => move(index + 1), index === steps.length - 1),
        iconButton(G.delete, "Remove step", () => { steps.splice(index, 1); if (!steps.length) steps.push(newStep("keys")); redo(); }),
      ],
    });
  });
  rows.push(card({
    header: "Runs from top to bottom",
    control: button("Add step", { icon: G.add, onclick: () => { steps.push(newStep("keys")); redo(); } }),
  }));
  return rows;
}

function adminCard(slice, description) {
  return card({ header: "Run as administrator", description, control: toggle(!!slice.admin, (on) => {
    if (on) slice.admin = true;
    else delete slice.admin;
    changed();
  }, "Run as administrator") });
}

function setAction(slice, kind, ring) {
  for (const key of [...ACTION_KEYS, "args", "console", "admin"]) delete slice[key];
  if (kind === "window") slice.window = WINDOW_ACTIONS[0].value;
  else if (kind === "ring") slice.ring = state.model.rings.find((r) => r !== ring)?.name ?? "";
  else if (kind === "steps") slice.steps = [newStep("keys")];
  else if (kind !== "none") slice[kind] = "";
}

let drag = null;

function sliceUnder(e, ring, anywhere) {
  const box = e.currentTarget.getBoundingClientRect();
  const dx = e.clientX - (box.left + box.width / 2);
  const dy = e.clientY - (box.top + box.height / 2);
  const distance = Math.hypot(dx, dy);
  if (!anywhere && (distance < 28 || distance > 128)) return null;
  if (distance < 12) return null;
  const step = (2 * Math.PI) / ring.slices.length;
  const angle = (Math.atan2(dx, -dy) + 2 * Math.PI) % (2 * Math.PI);
  return Math.floor((angle + step / 2) / step) % ring.slices.length;
}

function startDrag(e, ring) {
  if (e.button !== 0) return;
  const index = sliceUnder(e, ring, false);
  if (index == null) return;
  drag = { from: index, at: index, moved: false };
  try { e.currentTarget.setPointerCapture(e.pointerId); } catch { }
}

function moveDrag(e, ring) {
  if (!drag) return;
  const index = sliceUnder(e, ring, true);
  if (index == null || index === drag.at) return;
  const [slice] = ring.slices.splice(drag.at, 1);
  ring.slices.splice(index, 0, slice);
  drag.at = index;
  drag.moved = true;
  state.slice = index;
  e.currentTarget.classList.add("dragging");
  refreshPreview();
}

function endDrag(e, ring) {
  if (!drag) return;
  const { from, moved } = drag;
  drag = null;
  e.currentTarget.classList.remove("dragging");
  if (moved) {
    changed();
    refreshSliceEditor(ring);
  } else {
    selectSlice(ring, from);
  }
}

function refreshSliceEditor(ring) {
  document.querySelector(".ring-layout")?.lastElementChild?.replaceWith(sliceEditor(ring));
}

function selectSlice(ring, index) {
  if (index === state.slice) return;
  state.slice = index;
  closeFlyout();
  const editor = document.querySelector(".ring-layout")?.lastElementChild;
  if (!editor) return render();
  editor.replaceWith(sliceEditor(ring));
  refreshPreview();
}

let previewSeq = 0;
let lastPreview = "";

async function refreshPreview() {
  if (state.page !== "rings" || !state.model || state.problem) return;
  const seq = ++previewSeq;
  const ring = currentRing();
  const reply = await ask({ type: "preview", ring: JSON.parse(JSON.stringify(ring)), selected: state.slice, scale: window.devicePixelRatio });
  const img = document.getElementById("preview");
  if (seq !== previewSeq || !reply.png) return;
  lastPreview = reply.png;
  if (img) img.src = reply.png;
}

function openIconPicker(anchor, current, onpick) {
  const grid = h("div", { class: "icon-grid", role: "listbox", "aria-label": "Icons" });
  const fill = (query) => {
    const q = query.trim().toLowerCase();
    const matches = state.icons.filter((code) => !q || (ICON_NAMES[code] || "").toLowerCase().includes(q) || code.toString(16).includes(q));
    grid.replaceChildren(...matches.slice(0, 800).map((code) =>
      h("button", {
        class: `icon-cell${code === current ? " selected" : ""}`,
        title: `${ICON_NAMES[code] || "Icon"} (${code.toString(16).toUpperCase()})`,
        "aria-label": ICON_NAMES[code] || code.toString(16),
        onclick: () => { closeFlyout(); onpick(code); },
      }, String.fromCodePoint(code))));
  };
  const search = textbox("", fill, { placeholder: "Search icons", label: "Search icons" });
  const file = button("Choose a file", {
    icon: G.folder,
    onclick: async () => {
      closeFlyout();
      const reply = await ask({ type: "browse", icon: true });
      if (reply.path) onpick(reply.path);
    },
  });
  fill("");
  showFlyout(anchor, [h("div", { class: "icon-flyout-bar" }, search, file), grid], 0, "icon-flyout");
  search.focus();
}

function addSlice(ring) {
  if (ring.slices.length >= MAX_SLICES) return;
  ring.slices.splice(state.slice + 1, 0, { label: "New slice", icon: "E734" });
  state.slice += 1;
  changed();
  render();
}

function deleteSlice(ring) {
  if (ring.slices.length < 2) return;
  ring.slices.splice(state.slice, 1);
  state.slice = Math.max(0, state.slice - 1);
  changed();
  render();
}

function moveSlice(ring, direction) {
  const n = ring.slices.length;
  const to = (state.slice + direction + n) % n;
  [ring.slices[state.slice], ring.slices[to]] = [ring.slices[to], ring.slices[state.slice]];
  state.slice = to;
  changed();
  render();
}

function nameProblem(name, own) {
  if (!name.trim()) return "Give the ring a name.";
  if (state.model.rings.some((r) => r !== own && r.name === name.trim())) return "There's already a ring with that name.";
  return null;
}

const STARTERS = [
  { id: "empty", label: "An empty ring", slices: [{ label: "New slice", icon: "E734" }] },
  {
    id: "browser", label: "Browser", name: "browser", apps: ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe"],
    slices: [
      { label: "New tab", icon: "E710", keys: "Ctrl+T" },
      { label: "Next tab", icon: "E76C", keys: "Ctrl+Tab" },
      { label: "Forward", icon: "E72A", keys: "Alt+Right" },
      { label: "Reload", icon: "E72C", keys: "F5" },
      { label: "Close tab", icon: "E711", keys: "Ctrl+W" },
      { label: "Reopen tab", icon: "E7A7", keys: "Ctrl+Shift+T" },
      { label: "Back", icon: "E72B", keys: "Alt+Left" },
      { label: "Previous tab", icon: "E76B", keys: "Ctrl+Shift+Tab" },
    ],
  },
  {
    id: "media", label: "Media", name: "media",
    slices: [
      { label: "Play / Pause", icon: "E768", keys: "MediaPlayPause" },
      { label: "Louder", icon: "E767", keys: "VolumeUp" },
      { label: "Next track", icon: "E893", keys: "MediaNext" },
      { label: "Quieter", icon: "E993", keys: "VolumeDown" },
      { label: "Mute", icon: "E74F", keys: "VolumeMute" },
      { label: "Sound settings", icon: "E713", launch: "ms-settings:sound" },
      { label: "Previous track", icon: "E892", keys: "MediaPrev" },
      { label: "Stop", icon: "E71A", keys: "MediaStop" },
    ],
  },
  {
    id: "windows", label: "Windows", name: "windows",
    slices: [
      { label: "Maximize", icon: "E922", window: "maximize" },
      { label: "Snap right", icon: "E76C", keys: "Win+Right" },
      { label: "Next monitor", icon: "E7F4", window: "next-monitor" },
      { label: "Keep on top", icon: "E718", window: "topmost" },
      { label: "Minimize", icon: "E921", window: "minimize" },
      { label: "Show desktop", icon: "E770", keys: "Win+D" },
      { label: "Task view", icon: "E7C4", keys: "Win+Tab" },
      { label: "Snap left", icon: "E76B", keys: "Win+Left" },
    ],
  },
  {
    id: "office", label: "Office", name: "office", apps: ["winword.exe", "excel.exe", "powerpnt.exe", "outlook.exe", "onenote.exe"],
    slices: [
      { label: "Save", icon: "E74E", keys: "Ctrl+S" },
      { label: "Redo", icon: "E7A6", keys: "Ctrl+Y" },
      { label: "Bold", icon: "E8DD", keys: "Ctrl+B" },
      { label: "Italic", icon: "E8DB", keys: "Ctrl+I" },
      { label: "Underline", icon: "E8DC", keys: "Ctrl+U" },
      { label: "Print", icon: "E749", keys: "Ctrl+P" },
      { label: "Find", icon: "E721", keys: "Ctrl+F" },
      { label: "Undo", icon: "E7A7", keys: "Ctrl+Z" },
    ],
  },
  {
    id: "code", label: "VS Code", name: "code", apps: ["code.exe"],
    slices: [
      { label: "Command palette", icon: "E765", keys: "Ctrl+Shift+P" },
      { label: "Go to file", icon: "E8E5", keys: "Ctrl+P" },
      { label: "Go to definition", icon: "E72A", keys: "F12" },
      { label: "Rename symbol", icon: "E8AC", keys: "F2" },
      { label: "Search in files", icon: "E721", keys: "Ctrl+Shift+F" },
      { label: "Format", icon: "E8E4", keys: "Shift+Alt+F" },
      { label: "Go back", icon: "E72B", keys: "Alt+Left" },
      { label: "Sidebar", icon: "E700", keys: "Ctrl+B" },
    ],
  },
  {
    id: "explorer", label: "File Explorer", name: "explorer", apps: ["explorer.exe"],
    note: "Windows runs the desktop and the taskbar in the same app, so it takes over there too.",
    slices: [
      { label: "Up one folder", icon: "E74A", keys: "Alt+Up" },
      { label: "Forward", icon: "E72A", keys: "Alt+Right" },
      { label: "New window", icon: "E8A7", keys: "Ctrl+N" },
      { label: "Rename", icon: "E8AC", keys: "F2" },
      { label: "Properties", icon: "E946", keys: "Alt+Enter" },
      { label: "New folder", icon: "E8F4", keys: "Ctrl+Shift+N" },
      { label: "Back", icon: "E72B", keys: "Alt+Left" },
      { label: "Copy path", icon: "E71B", keys: "Ctrl+Shift+C" },
    ],
  },
];

function freeName(name) {
  let free = name;
  for (let n = 2; state.model.rings.some((r) => r.name === free); n++) free = `${name} ${n}`;
  return free;
}

function starterDescription(starter) {
  if (starter.id === "empty") return "One slice to start from.";
  const apps = starter.apps ? ` Opens instead of your usual ring while ${starter.apps.slice(0, 3).map((a) => a.replace(/\.exe$/, "")).join(", ")}${starter.apps.length > 3 ? " or a similar app" : ""} is in front.` : "";
  return `${starter.slices.map((s) => s.label).join(", ")}.${apps}${starter.note ? ` ${starter.note}` : ""}`;
}

async function newRing() {
  let starter = STARTERS[0];
  let typed = false;
  const input = textbox("", () => { typed = true; }, { placeholder: "Name", label: "Ring name" });
  const about = h("p", { class: "dialog-text starter-about" }, starterDescription(starter));
  const pick = combo(STARTERS.map((s) => ({ value: s.id, label: s.label })), starter.id, (id) => {
    starter = STARTERS.find((s) => s.id === id);
    pick.querySelector(".combo-text").textContent = starter.label;
    about.textContent = starterDescription(starter);
    if (!typed || !input.value.trim()) { input.value = starter.name ? freeName(starter.name) : ""; typed = false; }
  }, { width: "100%", label: "Start with" });
  const body = h("div", { class: "new-ring" },
    h("label", { class: "field-label" }, "Start with"), pick, about,
    h("label", { class: "field-label" }, "Name"), input);
  const ok = await dialog({ title: "New ring", body, primary: "Create", check: () => nameProblem(input.value, null) });
  if (!ok) return;
  const ring = { name: input.value.trim(), slices: JSON.parse(JSON.stringify(starter.slices)) };
  if (starter.apps) {
    ring.apps = [...starter.apps];
    ring.replaces = (state.model.rings.find((r) => r.name === "default") || state.model.rings[0]).name;
  }
  state.model.rings.push(ring);
  state.ring = state.model.rings.length - 1;
  state.slice = 0;
  changed();
  render();
}

async function renameRing() {
  const ring = currentRing();
  const input = textbox(ring.name, null, { label: "Ring name" });
  const ok = await dialog({ title: "Rename ring", body: input, primary: "Rename", check: () => nameProblem(input.value, ring) });
  if (!ok) return;
  const name = input.value.trim();
  for (const trigger of state.model.triggers) if ((trigger.ring || "default") === ring.name) trigger.ring = name;
  for (const other of state.model.rings) {
    if (other.replaces === ring.name) other.replaces = name;
    for (const slice of other.slices) if (slice.ring === ring.name) slice.ring = name;
  }
  ring.name = name;
  changed();
  render();
}

async function deleteRing() {
  const ring = currentRing();
  const ok = await dialog({ title: `Delete "${ring.name}"?`, body: h("p", null, "Its slices will be gone. Triggers that open it will open another ring instead."), primary: "Delete" });
  if (!ok) return;
  state.model.rings.splice(state.ring, 1);
  const fallback = state.model.rings[0].name;
  for (const trigger of state.model.triggers) if ((trigger.ring || "default") === ring.name) trigger.ring = fallback;
  for (const other of state.model.rings) {
    if (other.replaces === ring.name) {
      const next = state.model.rings.find((r) => r !== other);
      if (next) other.replaces = next.name;
      else { delete other.replaces; other.apps = []; }
    }
    for (const slice of other.slices) if (slice.ring === ring.name) setAction(slice, "none", other);
  }
  state.ring = 0;
  state.slice = 0;
  changed();
  render();
}

function ringsReachedFrom(ring) {
  const found = [ring];
  for (let i = 0; i < found.length; i++) {
    for (const slice of found[i].slices) {
      const next = state.model.rings.find((r) => r.name === slice.ring);
      if (next && !found.includes(next)) found.push(next);
    }
  }
  return found;
}

async function exportRing() {
  const rings = ringsReachedFrom(currentRing());
  const reply = await ask({ type: "exportRings", rings: JSON.parse(JSON.stringify(rings)) });
  if (reply.error) await dialog({ title: "The ring wasn't exported", body: h("p", null, reply.error), primary: "OK", cancel: false });
}

function describeAction(slice) {
  const admin = slice.admin ? " as administrator" : "";
  if (slice.launch != null) return `Opens “${[slice.launch, slice.args].filter(Boolean).join(" ")}”${admin}`;
  if (slice.run != null) return `Runs “${slice.run}”${admin}`;
  return null;
}

async function importRings() {
  const reply = await ask({ type: "importRings" });
  if (reply.error) return dialog({ title: "This ring can't be imported", body: h("p", null, reply.error), primary: "OK", cancel: false });
  const incoming = reply.rings;
  if (!incoming || !incoming.length) return;
  const nested = new Set(incoming.flatMap((r) => r.slices.map((s) => s.ring)).filter(Boolean));
  const main = incoming.find((r) => !nested.has(r.name)) || incoming[0];
  const ordered = [main, ...incoming.filter((r) => r !== main)];
  const risky = ordered.flatMap((r) => r.slices.map((s) => [s.label, describeAction(s)]).filter(([, text]) => text));
  const body = h("div", { class: "import-summary" },
    h("p", null, ordered.length > 1
      ? `“${main.name}” comes with ${ordered.length - 1} more ring${ordered.length > 2 ? "s" : ""} it opens: ${ordered.slice(1).map((r) => `“${r.name}”`).join(", ")}.`
      : `“${main.name}” has ${main.slices.length} slice${main.slices.length > 1 ? "s" : ""}.`),
    !main.apps?.length && h("p", null, "To open it afterwards, pick it in a trigger or in a slice that opens another ring."),
    risky.length > 0 && h("div", { class: "infobar caution" }, glyph(G.warning),
      h("div", { class: "infobar-text" },
        h("span", { class: "infobar-title" }, "Some slices start programs. Only import rings from people you trust."),
        h("ul", { class: "import-list" }, risky.map(([label, text]) => h("li", null, h("strong", null, label), ` · ${text}`))))));
  const ok = await dialog({ title: `Import “${main.name}”?`, body, primary: "Import" });
  if (!ok) return;

  const taken = new Set(state.model.rings.map((r) => r.name));
  const renamed = new Map();
  for (const ring of ordered) {
    let name = ring.name;
    for (let n = 2; taken.has(name); n++) name = `${ring.name} ${n}`;
    taken.add(name);
    renamed.set(ring.name, name);
  }
  const fallback = (state.model.rings.find((r) => r.name === "default") || state.model.rings[0]).name;
  for (const ring of ordered) {
    ring.name = renamed.get(ring.name);
    for (const slice of ring.slices) if (slice.ring != null) slice.ring = renamed.get(slice.ring) ?? slice.ring;
    if (ring.replaces != null) ring.replaces = renamed.get(ring.replaces) ?? (taken.has(ring.replaces) ? ring.replaces : fallback);
    if (ring.apps?.length && !ring.replaces) ring.replaces = fallback;
  }
  state.model.rings.push(...ordered);
  state.ring = state.model.rings.indexOf(main);
  state.slice = 0;
  changed();
  render();
}

function triggerInput(trigger) {
  return trigger.mouse || trigger.keys || "";
}

function setTriggerInput(trigger, value) {
  const last = value.split("+").pop().trim().toLowerCase();
  if (MOUSE_BUTTONS.includes(last)) {
    delete trigger.keys;
    trigger.mouse = value;
    trigger.tap = trigger.tap || "passthrough";
  } else {
    delete trigger.mouse;
    delete trigger.tap;
    trigger.keys = value;
  }
}

function renderTriggers(page) {
  const { triggers, rings } = state.model;
  page.append(h("h1", null, "Triggers"));
  const list = h("div", { class: "stack" });
  triggers.forEach((trigger, index) => list.append(triggerExpander(trigger, index, triggers, rings)));
  page.append(list);
  page.append(h("div", { style: "margin-top: 16px" }, button("Add trigger", {
    icon: G.add,
    onclick: () => {
      triggers.push({ mouse: "Middle", ring: rings[0].name, tap: "passthrough" });
      state.expanded.add(triggers.length - 1);
      changed();
      render();
    },
  })));
}

function triggerProblem(text) {
  if (!text) return "A trigger needs a button or shortcut. To get rid of this one, delete the trigger instead.";
  const parts = text.split("+");
  const key = parts.pop();
  if (parts.length || /^(F1[3-9]|F2[0-4]|Middle|X1|X2)$/i.test(key)) return null;
  return `${key} on its own would stop working everywhere else. Add Ctrl, Alt, Shift or Win, or use F13 to F24.`;
}

function triggerExpander(trigger, index, triggers, rings) {
  const isMouse = !!trigger.mouse;
  const ringName = trigger.ring || "default";
  const tapText = trigger.tap === "sticky" ? "a tap keeps it open" : "a tap clicks as usual";
  const expanded = state.expanded.has(index);

  const header = h("div", { class: "card clickable", role: "button", tabindex: "0", "aria-expanded": String(expanded) },
    glyph(isMouse ? G.mouse : G.keyboard),
    h("div", { class: "card-text" },
      h("span", { class: "card-header" }, `Opens “${ringName}”`),
      h("span", { class: "card-description" }, isMouse ? `Hold the button, ${tapText}` : "Hold the keys or tap them")),
    h("div", { class: "card-control" }, keycaps(triggerInput(trigger)), glyph(G.chevronDown, "chevron")));
  const flip = () => {
    if (state.expanded.has(index)) state.expanded.delete(index);
    else state.expanded.add(index);
    render();
  };
  header.addEventListener("click", flip);
  header.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); flip(); } });

  const rows = [
    card({ header: "Button or shortcut", control: shortcutControl(triggerInput(trigger), {
      title: "Button or shortcut",
      allowMouse: true,
      check: triggerProblem,
      onsave: (value) => { setTriggerInput(trigger, value); changed(); render(); },
    }) }),
    card({ header: "Opens", control: combo(rings.map((r) => ({ value: r.name, label: r.name })), ringName, (v) => { trigger.ring = v; changed(); render(); }, { width: "200px", label: "Ring" }) }),
  ];
  if (isMouse) {
    rows.push(card({
      header: "Quick tap",
      control: combo([
        { value: "passthrough", label: "Clicks as usual" },
        { value: "sticky", label: "Keeps the ring open" },
      ], trigger.tap || "passthrough", (v) => { trigger.tap = v; changed(); render(); }, { width: "200px", label: "Quick tap" }),
    }));
  }
  rows.push(card({
    header: "Remove this trigger",
    control: button("Remove", {
      disabled: triggers.length < 2,
      onclick: () => {
        triggers.splice(index, 1);
        state.expanded = new Set([...state.expanded].filter((i) => i !== index).map((i) => (i > index ? i - 1 : i)));
        changed();
        render();
      },
    }),
  }));

  return h("div", { class: `expander${expanded ? "" : " collapsed"}` }, header, h("div", { class: "expander-content" }, rows));
}

function renderGeneral(page) {
  const excludedBox = textbox((state.model.excluded_apps || []).join("\n"), (v) => {
    state.model.excluded_apps = v.split("\n").map((a) => a.trim()).filter(Boolean);
    changed();
  }, { multiline: true, width: "260px", placeholder: "game.exe", label: "Excluded apps" });
  page.append(h("h1", null, "General"),
    h("div", { class: "card about" }, ringSymbol(40),
      h("div", { class: "card-text" },
        h("span", { class: "about-name" }, "Revolve"),
        h("span", { class: "card-description" }, `Version ${state.version}${state.elevated ? " · Running as administrator" : ""}`)),
      h("div", { class: "card-control" }, button("GitHub", { icon: G.link, onclick: () => send({ type: "openProject" }) }))),
    group("Behavior",
      card({ icon: G.power, header: "Start with Windows", control: toggle(state.autostart, (on) => send({ type: "autostart", on }), "Start with Windows") }),
      card({
        icon: G.admin,
        header: "Run as administrator",
        description: "Lets the ring work in apps that run as administrator, like Task Manager. Revolve restarts and Windows asks for permission once.",
        control: toggle(!!state.model.run_as_admin, (on) => { state.model.run_as_admin = on; changed(); }, "Run as administrator"),
      })),
    group("Appearance",
      card({
        icon: G.size,
        header: "Ring size",
        description: "Large is easier to hit on a high-resolution screen, small covers less of what you're working on",
        control: combo([
          { value: "small", label: "Small" },
          { value: "normal", label: "Normal" },
          { value: "large", label: "Large" },
        ], state.model.ring_size || "normal", (v) => { state.model.ring_size = v; changed(); render(); }, { width: "160px", label: "Ring size" }),
      }),
      card({
        icon: G.text,
        header: "Show labels",
        description: "The name of the slice you point at, in the centre of the ring",
        control: toggle(state.model.labels !== false, (on) => { state.model.labels = on; changed(); }, "Show labels"),
      })),
    group("Gestures",
      card({
        icon: G.gesture,
        header: "Open rings while you drag",
        description: "Drag to a slice that opens another ring, then turn or pause. It opens right where you are, so the whole path is one stroke. With a shortcut, keep holding Ctrl, Alt or Win and let go to choose.",
        control: toggle(state.model.gestures !== false, (on) => { state.model.gestures = on; changed(); render(); }, "Open rings while you drag"),
      }),
      state.model.gestures !== false ? card({
        icon: G.timer,
        header: "Pause to open",
        description: "How long to rest on a slice before its ring opens",
        control: combo([
          { value: "short", label: "Short" },
          { value: "normal", label: "Normal" },
          { value: "long", label: "Long" },
        ], state.model.gesture_pause || "normal", (v) => { state.model.gesture_pause = v; changed(); }, { width: "160px", label: "Pause to open" }),
      }) : null),
    group("Excluded apps",
      h("div", { class: "card tall" }, glyph(G.block),
        h("div", { class: "card-text" },
          h("span", { class: "card-header" }, "Apps where Revolve stays out of the way"),
          h("span", { class: "card-description" }, "Its buttons and keys work as usual while one of these is in front. One app per line, like game.exe.")),
        h("div", { class: "card-control column" }, excludedBox, runningAppsButton((name) => {
          state.model.excluded_apps = [...new Set([...(state.model.excluded_apps || []), name])];
          excludedBox.value = state.model.excluded_apps.join("\n");
          changed();
        })))),
    group("Config file",
      card({ icon: G.document, header: "Location", description: state.configPath, control: button("Open", { onclick: () => send({ type: "openConfig" }) }) })),
    group("Help",
      card({
        icon: G.feedback,
        header: "Report a problem",
        description: "Opens a new issue on GitHub with your Revolve and Windows version and the recent log filled in. You can read and change all of it before you send it.",
        control: button("Report", { onclick: () => send({ type: "reportProblem" }) }),
      }),
      card({ icon: G.log, header: "Log", description: state.logPath, control: button("Open", { onclick: () => send({ type: "openLog" }) }) })));
}

function group(title, ...cards) {
  return h("section", { class: "group" }, h("h2", null, title), h("div", { class: "stack" }, cards));
}

send({ type: "ready" });
