"use strict";
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const KINDS = {
  person: "People", company: "Companies", ssn: "SSNs", ein: "EINs", sin: "SINs (Canada)", bn: "Business numbers (Canada)", address: "Addresses",
  email: "Emails", phone: "Phone numbers", account: "Account numbers", birthdate: "Birth dates", id: "Other IDs", url: "Web addresses",
  secret: "Passwords and codes", date: "All other dates", custom: "Added by you",
};
const FLAGS = {
  scan: "This page is mostly a picture, so text on it may not have been read.",
  no_text: "This page shows content but has no readable text.",
  garbled: "This page's font hides its text, so names on it may have been missed.",
  missing_field: "A filled-in form field could not be matched to the page.",
};
const STATES = { empty: "looks empty", unread: "has something I couldn't read", no_label: "wasn't found" };

let view = { docs: [], entities: [], off: [], custom: [] };
let at = null; // { doc, page }
let imageKey = "";
let record = null;
let busy = false;

/** Small element builder; text always goes in as text, never as markup. */
function el(tag, props = {}, ...kids) {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k.startsWith("on")) n.addEventListener(k.slice(2), v);
    else if (k.startsWith("aria-")) n.setAttribute(k, v);
    else n[k] = v;
  }
  n.append(...kids.filter((k) => k != null));
  return n;
}

function say(text, bad = false) {
  $("status").textContent = text;
  $("status").classList.toggle("bad", bad);
}

function setBusy(on) {
  busy = on;
  for (const id of ["add", "add2", "export", "clear"]) $(id).disabled = on;
}

async function edit(change) {
  try {
    view = await invoke("edit", { edit: change });
    say("");
  } catch (e) {
    say(e, true);
  }
  draw();
}

// ---- adding files ----

async function addFiles(paths, password = null) {
  if (!paths.length || busy) return;
  setBusy(true);
  say("Reading…");
  let failed = [];
  try {
    failed = await invoke("add_files", { paths, password });
    view = await invoke("view");
    say("");
  } catch (e) {
    say(e, true);
  }
  setBusy(false);
  draw();
  const other = failed.filter((f) => !f.needs_password);
  if (other.length) say(other.map((f) => `${f.name}: ${f.message}`).join("  "), true);
  for (const f of failed.filter((f) => f.needs_password)) {
    const pw = await ask(`${f.name} is locked. Enter its password to open it.`, "Open", { type: "password", label: "Password" });
    if (pw) await addFiles([f.path], pw);
  }
}

/** Resolves to true / the typed text, or null when cancelled. */
function ask(message, yes, input) {
  const d = $("ask");
  const field = input && el("input", { type: input.type, "aria-label": input.label });
  const form = el("form", { method: "dialog" }, el("p", {}, message), field,
    el("div", { className: "row" }, el("button", { type: "button", onclick: () => d.close("") }, "Cancel"), el("button", { className: "primary", value: "ok" }, yes)));
  d.replaceChildren(form);
  d.returnValue = "";
  d.showModal();
  return new Promise((done) => d.addEventListener("close", () => done(d.returnValue === "ok" ? (field ? field.value : true) : null), { once: true }));
}

// ---- drawing ----

const current = () => {
  const doc = at && view.docs.find((d) => d.id === at.doc);
  return doc && doc.pages[at.page] ? { doc, page: doc.pages[at.page] } : null;
};
const unchecked = (p) => p.flags.length > 0 && !p.reviewed;

function draw() {
  closeMenu();
  if (!current()) at = view.docs.length ? { doc: view.docs[0].id, page: 0 } : null;
  const has = view.docs.length > 0;
  for (const id of ["files", "viewer", "panel", "clear", "style", "export"]) $(id).hidden = !has;
  $("empty").hidden = has;
  if (!has) { imageKey = ""; return; }
  drawFiles();
  drawPage();
  drawPanel();
}

function go(doc, page) {
  at = { doc, page };
  draw();
  $("viewer").scrollTop = 0;
}

function drawFiles() {
  const out = [];
  for (const d of view.docs) {
    out.push(el("div", { className: "file" }, el("span", {}, d.name), el("button", { title: "Remove this file", "aria-label": `Remove ${d.name}`, onclick: () => edit({ kind: "remove_doc", doc: d.id }) }, "✕")));
    d.pages.forEach((p, i) => {
      const n = p.marks.filter((m) => m.on).length + p.boxes.length;
      out.push(el("button", { className: "page", "aria-current": String(at.doc === d.id && at.page === i), onclick: () => go(d.id, i) },
        `Page ${i + 1}${p.form ? ` · ${p.form.form}` : ""}`, unchecked(p) ? el("span", { className: "check" }, "Check") : el("span", { className: "n" }, String(n))));
    });
  }
  $("files").replaceChildren(...out);
}

async function drawPage() {
  const { doc, page } = current();
  const key = `${doc.id}:${at.page}`;
  const sheet = $("sheet");
  if (key !== imageKey) {
    imageKey = key;
    $("image").removeAttribute("src");
    sheet.style.aspectRatio = `${page.width} / ${page.height}`;
    const scale = Math.min(3, (920 / page.width) * Math.max(1.5, window.devicePixelRatio));
    invoke("page_image", { doc: doc.id, page: at.page, scale }).then((bytes) => {
      if (imageKey !== key) return;
      const url = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
      $("image").onload = () => URL.revokeObjectURL(url);
      $("image").src = url;
      $("image").alt = `${doc.name}, page ${at.page + 1}`;
    }, (e) => say(e, true));
  }
  drawNotice(doc, page);

  const place = (n, r, pad = 1) => Object.assign(n.style, {
    left: `${((r.x0 - pad) / page.width) * 100}%`, top: `${((r.y0 - pad / 2) / page.height) * 100}%`,
    width: `${((r.x1 - r.x0 + 2 * pad) / page.width) * 100}%`, height: `${((r.y1 - r.y0 + pad) / page.height) * 100}%`,
  });
  const out = [];
  for (const m of page.marks) {
    for (const r of m.rects) {
      const b = el("button", { className: `mark${m.on ? "" : " off"}`, title: `${m.label}${m.on ? "" : " (will stay visible)"}`, "aria-label": `${m.text}, ${m.on ? "hidden" : "visible"}`, onclick: (e) => markMenu(e, m) });
      b.dataset.label = m.label;
      place(b, r);
      out.push(b);
    }
  }
  for (const x of page.boxes) {
    const b = el("button", { className: "mark hand", title: "Covered by hand", "aria-label": "Box drawn by hand", onclick: (e) => openMenu(e, el("button", { onclick: () => edit({ kind: "remove_box", id: x.id }) }, "Remove this box")) });
    place(b, x.rect, 0);
    out.push(b);
  }
  $("marks").replaceChildren(...out);
}

function drawNotice(doc, page) {
  const n = $("notice");
  n.hidden = !page.flags.length || page.reviewed;
  if (n.hidden) return;
  const why = page.flags.filter((f) => FLAGS[f]).map((f) => FLAGS[f]);
  if (page.flags.includes("box_check")) {
    const miss = page.form.boxes.filter((b) => b.state !== "found").map((b) => `${b.name} ${STATES[b.state]}`);
    why.push(`This is a ${page.form.form}, but on it: ${miss.join("; ")}.`);
  }
  n.replaceChildren(el("p", {}, `${why.join(" ")} Drag a box over anything that should be hidden.`),
    el("button", { onclick: () => edit({ kind: "reviewed", doc: doc.id, page: at.page, on: true }) }, "I've checked this page"));
}

function drawPanel() {
  const groups = Object.keys(KINDS).map((k) => [k, view.entities.filter((e) => e.category === k)]).filter(([, v]) => v.length);
  const out = groups.flatMap(([k, list]) => [el("h2", {}, KINDS[k]), ...list.map((e) => {
    const light = (on) => document.querySelectorAll(".mark").forEach((m) => m.classList.toggle("lit", on && m.dataset.label === e.label));
    return el("label", { className: `entity${e.on ? "" : " off"}`, onmouseenter: () => light(true), onmouseleave: () => light(false) },
      el("input", { type: "checkbox", checked: e.on, onchange: (ev) => edit({ kind: "label", label: e.label, on: ev.target.checked }) }),
      el("span", { className: "v" }, e.value), el("span", { className: "c", title: "Times found" }, `${e.count}×`), el("span", { className: "l" }, `[${e.label}]`));
  })]);
  if (view.custom.length) {
    out.push(el("h2", {}, "Words you added"), ...view.custom.map((t) => el("div", { className: "entity" }, el("span", {}, ""), el("span", { className: "v" }, t),
      el("button", { className: "x", "aria-label": `Stop hiding ${t}`, onclick: () => edit({ kind: "remove_term", text: t }) }, "✕"))));
  }
  if (!out.length) out.push(el("h2", {}, "Nothing found. Check the pages and add anything missed."));
  $("entities").replaceChildren(...out);
  $("kind-list").replaceChildren(...Object.entries(KINDS).filter(([k]) => k !== "custom").map(([k, name]) =>
    el("label", {}, el("input", { type: "checkbox", checked: !view.off.includes(k), onchange: (e) => edit({ kind: "category", category: k, on: e.target.checked }) }), name)));
}

// ---- menus ----

function closeMenu() { $("menu").hidden = true; $("drag")?.remove(); }

function openMenu(e, ...kids) {
  // Keyboard activation has no pointer position, so use the element's.
  const r = e.target.getBoundingClientRect();
  const [x, y] = e.clientX || e.clientY ? [e.clientX, e.clientY] : [r.left, r.bottom];
  const m = $("menu");
  m.replaceChildren(...kids);
  m.hidden = false;
  m.style.left = `${Math.min(x, innerWidth - m.offsetWidth - 8)}px`;
  m.style.top = `${Math.min(y, innerHeight - m.offsetHeight - 8)}px`;
  m.querySelector("button")?.focus();
}

function markMenu(e, m) {
  const entity = view.entities.find((x) => x.label === m.label);
  openMenu(e, el("p", {}, m.text, el("small", {}, `[${m.label}] stands for ${entity.value}`)),
    entity.on ? el("button", { onclick: () => edit({ kind: "mark", id: m.id, on: !m.on }) }, m.on ? "Keep visible here" : "Hide here") : null,
    el("button", { onclick: () => edit({ kind: "label", label: m.label, on: !entity.on }) }, entity.on ? "Keep visible everywhere" : "Hide everywhere"));
}

const kindSelect = (node, chosen) => {
  node.replaceChildren(...Object.entries(KINDS).map(([k, name]) => el("option", { value: k, selected: k === chosen }, k === "custom" ? "Other" : name)));
  return node;
};

$("sheet").addEventListener("pointerdown", (e) => {
  if (e.button || e.target.closest(".mark")) return;
  closeMenu();
  const s = $("sheet").getBoundingClientRect();
  const { page } = current();
  const spot = { doc: at.doc, page: at.page };
  const box = $("sheet").appendChild(el("div", { id: "drag" }));
  const pos = (v) => [Math.min(Math.max(v.clientX - s.left, 0), s.width), Math.min(Math.max(v.clientY - s.top, 0), s.height)];
  const [x, y] = pos(e);
  let r = null;
  const move = (v) => {
    const [a, b] = pos(v);
    r = { l: Math.min(x, a), t: Math.min(y, b), w: Math.abs(a - x), h: Math.abs(b - y) };
    Object.assign(box.style, { left: `${r.l}px`, top: `${r.t}px`, width: `${r.w}px`, height: `${r.h}px` });
  };
  const end = (v) => {
    removeEventListener("pointermove", move);
    if (!r || r.w < 4 || r.h < 4) return box.remove();
    const k = page.width / s.width;
    const rect = { x0: r.l * k, y0: r.t * k, x1: (r.l + r.w) * k, y1: (r.t + r.h) * k };
    const cat = kindSelect(el("select", { "aria-label": "Type" }), "custom");
    const add = (spread) => () => edit({ kind: "add_box", ...spot, rect, category: cat.value, spread });
    openMenu(v, cat, el("button", { className: "primary", onclick: add(true) }, "Hide this text everywhere"), el("button", { onclick: add(false) }, "Cover only this spot"), el("button", { onclick: closeMenu }, "Cancel"));
  };
  addEventListener("pointermove", move);
  addEventListener("pointerup", end, { once: true });
});
addEventListener("pointerdown", (e) => { if (!$("menu").hidden && !e.target.closest("#menu, .mark, #sheet")) closeMenu(); });
addEventListener("keydown", (e) => { if (e.key === "Escape") closeMenu(); });

// ---- saving ----

$("export").addEventListener("click", async () => {
  for (const d of view.docs) {
    const i = d.pages.findIndex(unchecked);
    if (i >= 0) {
      go(d.id, i);
      return say(`Check page ${i + 1} of ${d.name} before saving.`, true);
    }
  }
  setBusy(true);
  say("Saving and checking the result…");
  try {
    const done = await invoke("export", { style: $("style").value });
    say(done ? `Saved ${done.files.length / 2} redacted ${done.files.length === 2 ? "file" : "files"}, each as PDF and text. No hidden value could be read back from them.` : "");
  } catch (e) {
    say(e, true);
  }
  setBusy(false);
});

// ---- restoring ----

async function drawRecords() {
  try {
    const list = await invoke("records");
    if (!list.some((r) => r.id === record)) record = list[0]?.id ?? null;
    $("records").replaceChildren(...(list.length ? list.map((r) => el("div", { className: "record", "aria-current": String(r.id === record) },
      el("button", { onclick: () => { record = r.id; drawRecords(); } }, r.name, el("small", {}, `${new Date(r.created * 1000).toLocaleString()} · ${r.labels} labels`)),
      el("button", { className: "x", "aria-label": `Delete the key for ${r.name}`, onclick: async () => {
        if (await ask(`Delete the key for ${r.name}? Its labels can't be turned back into names afterwards.`, "Delete key")) { await invoke("delete_record", { id: r.id }); drawRecords(); }
      } }, "✕"))) : [el("p", {}, "Each time you save with labels, the key that turns them back into names appears here. Keys are encrypted and stay on this computer.")]));
    $("do-restore").disabled = !record;
  } catch (e) {
    say(e, true);
  }
}

$("do-restore").addEventListener("click", async () => {
  try {
    const r = await invoke("restore_text", { id: record, text: $("ai-text").value });
    $("real-text").value = r.text;
    $("copy").hidden = false;
    $("restore-note").textContent = `${r.replaced} replaced.${r.unknown.length ? ` Not in this key: ${r.unknown.join(", ")}.` : ""}`;
  } catch (e) {
    say(e, true);
  }
});
$("copy").addEventListener("click", () => { $("real-text").select(); document.execCommand("copy"); $("restore-note").textContent = "Copied."; });

// ---- wiring ----

function tab(name) {
  closeMenu();
  for (const t of ["redact", "restore"]) {
    $(t).hidden = t !== name;
    $(`tab-${t}`).setAttribute("aria-selected", String(t === name));
  }
  $("actions").hidden = name !== "redact";
  say("");
  if (name === "restore") drawRecords();
}
$("tab-redact").addEventListener("click", () => tab("redact"));
$("tab-restore").addEventListener("click", () => tab("restore"));
for (const id of ["add", "add2"]) $(id).addEventListener("click", async () => addFiles(await invoke("pick_files")));
$("clear").addEventListener("click", async () => { if (await ask("Remove all files and start over? Files already saved are not affected.", "Start over")) edit({ kind: "clear" }); });
$("term").addEventListener("submit", async (e) => {
  e.preventDefault();
  await edit({ kind: "add_term", text: $("term-text").value, category: $("term-cat").value });
  $("term-text").value = "";
});
kindSelect($("term-cat"), "person");
listen("progress", ({ payload: p }) => say(`Reading ${p.file}: page ${p.page} of ${p.pages}`));
listen("loading-model", () => say("Starting the detector. This takes a few seconds the first time."));
listen("tauri://drag-enter", () => document.body.classList.add("drop"));
listen("tauri://drag-leave", () => document.body.classList.remove("drop"));
listen("tauri://drag-drop", ({ payload }) => {
  document.body.classList.remove("drop");
  tab("redact");
  addFiles(payload.paths.filter((p) => p.toLowerCase().endsWith(".pdf")));
});
draw();
