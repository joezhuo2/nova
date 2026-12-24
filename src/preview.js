async function (op, input) {
  const args = input ?? {};
  const MOST = 20000;
  const CONTROL = [
    "a[href]", "button", "input:not([type=hidden])", "select", "textarea", "summary", "[onclick]",
    "[contenteditable='']", "[contenteditable=true]", "[contenteditable=plaintext-only]", "[tabindex]:not([tabindex^='-'])",
    ...["button", "link", "checkbox", "radio", "switch", "tab", "menuitem", "menuitemcheckbox", "menuitemradio", "option", "combobox", "textbox", "searchbox", "slider", "spinbutton", "treeitem"].map((r) => `[role=${r}]`),
  ].join();
  const BOXES = { nav: "navigation", main: "main", header: "header", footer: "footer", aside: "aside", form: "form", fieldset: "group", dialog: "dialog", table: "table" };
  const BOX_ROLES = ["navigation", "main", "banner", "contentinfo", "complementary", "form", "group", "dialog", "alertdialog", "alert", "status", "tablist", "tabpanel", "menu", "listbox", "region", "search", "table", "grid", "tree", "toolbar"];
  const nova = (globalThis.nova ??= { next: 0, refs: new Map(), ids: new WeakMap() });

  const fail = (why) => { throw { why }; };
  const squash = (s) => (s ?? "").replace(/\s+/g, " ").trim();
  const short = (s, most = 100) => ((s = squash(s)), s.length > most ? `${s.slice(0, most - 1)}…` : s);
  const quoted = (s, most) => JSON.stringify(short(s, most));
  const styled = (el) => el.ownerDocument.defaultView.getComputedStyle(el);
  const above = (el) => el.assignedSlot ?? el.parentElement ?? el.getRootNode().host ?? null;
  const boxed = (el) => el.checkVisibility() || styled(el).display === "contents";
  const visible = (el) => el.checkVisibility() && styled(el).visibility === "visible";
  const type = (el) => (el.localName === "input" ? el.type : "");
  const secret = (el) => el.localName === "input" && /passw/i.test([el.type, el.autocomplete, el.name, el.id].join(" "));
  const ticks = (el) => ["checkbox", "radio"].includes(type(el));
  const typed = (el) => el.localName === "textarea" || (el.localName === "input" && !ticks(el) && !["button", "submit", "reset", "image", "file"].includes(el.type));
  const pointy = (el) => { const up = above(el); return styled(el).cursor === "pointer" && !(up && styled(up).cursor === "pointer"); };
  const labels = (el) => el.localName === "label" && el.control && !boxed(el.control);

  const words = (el) => {
    let said = "";
    const walk = el.ownerDocument.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    while (said.length < 400 && walk.nextNode()) {
      const up = walk.currentNode.parentElement;
      if (!up.closest("select,textarea,script,style,noscript,template") && (up === el || boxed(up))) said += walk.currentNode.data;
    }
    return squash(said) || squash(el.querySelector("img[alt]")?.alt) || squash(el.querySelector("svg title")?.textContent);
  };
  const named = (el) => {
    const by = (el.getAttribute("aria-labelledby") ?? "").split(/\s+/).filter(Boolean).map((id) => el.getRootNode().getElementById?.(id)).filter(Boolean).map(words).join(" ");
    const field = ["input", "select", "textarea"].includes(el.localName);
    const own = field ? [...(el.labels ?? [])].map(words).join(" ") : el.isContentEditable ? "" : words(el);
    const press = ["button", "submit", "reset"].includes(type(el)) ? el.value || type(el) : "";
    return squash(by) || squash(el.getAttribute("aria-label")) || own || press || squash(el.placeholder) || squash(el.getAttribute("alt")) || squash(el.title) || squash(el.name);
  };
  const what = (el) => {
    const role = el.getAttribute("role");
    if (el.localName === "input") {
      if (secret(el)) return "password field";
      if (ticks(el)) return role === "switch" ? role : el.type;
      if (["button", "submit", "reset", "image"].includes(el.type)) return "button";
      return el.type === "text" ? role ?? "textbox" : `${el.type} field`;
    }
    if (role && role !== "presentation" && role !== "none") return role;
    if (labels(el)) return `label of a ${el.control.type ?? "field"}`;
    return { a: "link", button: "button", select: "select", textarea: "textbox", summary: "summary" }[el.localName] ?? (el.isContentEditable ? "editor" : "clickable");
  };
  const told = (el) => `${what(el)} ${quoted(named(el))}`;
  const off = (el) => el.matches(":disabled") || !!el.closest("[aria-disabled=true]");
  const choice = (o) => quoted(o.label || o.value, 60);
  const state = (el) => {
    const all = [];
    const box = labels(el) ? el.control : el;
    if (ticks(box)) all.push(box.checked ? "checked" : "not checked");
    else if (secret(el)) all.push(el.value ? "filled, value never shown" : "empty");
    else if (typed(el)) all.push(`= ${quoted(el.value, 200)}`);
    else if (el.isContentEditable) all.push(`= ${quoted(words(el), 200)}`);
    if (el.localName === "select") {
      const options = [...el.options];
      all.push(`= ${[...el.selectedOptions].map(choice).join(", ") || "nothing"}`, `options: ${options.slice(0, 25).map(choice).join(", ")}${options.length > 25 ? ` and ${options.length - 25} more` : ""}`);
    }
    if (el.localName === "a" && el.getAttribute("href")) all.push(`to ${short(el.getAttribute("href"), 200)}`);
    if (off(el)) all.push("disabled");
    if (el.readOnly) all.push("read-only");
    if (el.required) all.push("required");
    for (const k of ["checked", "expanded", "selected", "pressed", "current", "invalid"]) {
      const v = el.getAttribute(`aria-${k}`);
      if (v && (v !== "false" || k === "expanded" || k === "checked")) all.push(`${k}: ${short(v, 20)}`);
    }
    return all.map((s) => ` ${s}`).join(";");
  };
  const ref = (el) => {
    let id = nova.ids.get(el);
    if (!id) {
      id = `e${++nova.next}`;
      nova.ids.set(el, id);
      nova.refs.set(id, new WeakRef(el));
    }
    return id;
  };

  const find = () => {
    if (args.ref) {
      const id = String(args.ref).replace(/[[\]\s]/g, "");
      const el = nova.refs.get(id)?.deref();
      if (!el?.isConnected || !el.ownerDocument.defaultView) fail(`${short(id, 20)} is not on this page now: the page changed or another one loaded. Call preview_read for new refs`);
      return el;
    }
    if (!args.selector) fail("Pass a ref from preview_read, or a CSS selector");
    let all = [];
    try {
      all = [...document.querySelectorAll(String(args.selector))];
    } catch {
      fail(`${short(String(args.selector))} is not a valid CSS selector`);
    }
    if (!all.length) fail(`Nothing on the page matches ${short(String(args.selector))}`);
    return all.find(visible) ?? all[0];
  };
  const usable = (el) => {
    if (!visible(el)) fail(`The ${told(el)} is hidden: something on the page must show it first`);
    if (off(el)) fail(`The ${told(el)} is disabled`);
    if (args.expect !== undefined && told(el) !== args.expect) fail(`The user agreed to the ${args.expect}, but it is now the ${told(el)}: nothing was done`);
  };
  const mark = (el, ms = 5000) => {
    nova.mark?.remove();
    const at = el.getBoundingClientRect();
    const box = (nova.mark = el.ownerDocument.createElement("div"));
    box.style.cssText = `all:initial;position:fixed;box-sizing:border-box;pointer-events:none;z-index:2147483647;left:${at.left - 4}px;top:${at.top - 4}px;width:${at.width + 8}px;height:${at.height + 8}px;border:2px solid ${args.ring};border-radius:8px;`;
    el.ownerDocument.documentElement.append(box);
    box.animate([{ opacity: 1 }, { opacity: 1, offset: 0.8 }, { opacity: 0 }], ms).onfinish = () => box.remove();
  };
  const plain = (el) => {
    if (el.localName !== "a" || !el.href || el.hasAttribute("download") || !["", "link"].includes(el.getAttribute("role") ?? "")) return false;
    const to = new URL(el.href);
    const here = to.pathname === location.pathname && to.search === location.search;
    return ["http:", "https:"].includes(to.protocol) && to.host === location.host && !(here && el.getAttribute("href").includes("#"));
  };
  const folds = (el) => {
    if (el.querySelector(CONTROL) || el.closest("a[href]") || el.hasAttribute("aria-pressed") || el.hasAttribute("aria-checked")) return false;
    if (el.localName === "summary") return el.parentElement?.localName === "details";
    return el.matches("button,[role=button]") && el.hasAttribute("aria-expanded") && !(el.form && el.type !== "button");
  };
  const look = (el) => {
    usable(el);
    el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    mark(el, 180000);
    const click = args.act === "click";
    return { label: told(el), go: click && plain(el) ? el.href : null, fold: click && folds(el) };
  };

  const read = (root) => {
    const lines = [];
    let [size, cut, run, lead] = [0, false, "", "text"];
    const put = (depth, said) => {
      if (cut) return;
      const line = "  ".repeat(Math.min(depth, 10)) + said;
      cut = size + line.length > MOST;
      lines.push(cut ? line.slice(0, Math.max(0, MOST - size)) : line);
      size += line.length + 1;
    };
    const flush = (depth) => {
      const said = squash(run);
      run = "";
      if (said) put(depth, lead === "-" ? `- ${said}` : `${lead}: ${said}`);
    };
    const inside = (el, depth, flat) => {
      const slotted = el.localName === "slot" ? el.assignedNodes() : [];
      const shown = styled(el).visibility === "visible";
      for (const node of slotted.length ? slotted : (el.shadowRoot ?? el).childNodes) {
        if (cut) return;
        if (node.nodeType === 3 && shown) run += node.data;
        if (node.nodeType === 1) one(node, depth, flat);
      }
    };
    const marked = (el, depth, as, flat) => {
      const was = lead;
      flush(depth);
      lead = as;
      inside(el, depth, flat);
      flush(depth);
      lead = was;
    };
    const one = (el, depth, flat) => {
      const tag = el.localName;
      if (/^(script|style|template|noscript|head|link|meta|title|base|datalist)$/.test(tag) || !boxed(el)) return;
      const style = styled(el);
      if (style.visibility === "visible" && (el.matches(CONTROL) || labels(el) || pointy(el))) {
        flush(depth);
        const holds = !["select", "textarea"].includes(tag) && !el.isContentEditable && (el.shadowRoot || el.querySelector(`${CONTROL},iframe`));
        put(depth, `[${ref(el)}] ${what(el)}${holds ? "" : ` ${quoted(named(el))}`}${state(el)}${holds ? ":" : ""}`);
        if (holds) {
          inside(el, depth + 1);
          flush(depth + 1);
        }
        return;
      }
      if (tag === "label" && el.control) return el.querySelectorAll(CONTROL).forEach((c) => one(c, depth));
      if (tag === "br") return void (run += " ");
      if (["img", "svg", "canvas", "video", "audio"].includes(tag)) {
        const said = squash(el.getAttribute("alt") ?? el.getAttribute("aria-label") ?? el.querySelector("title")?.textContent);
        if (!said && ["img", "svg"].includes(tag)) return;
        flush(depth);
        return put(depth, tag === "canvas" ? `canvas ${quoted(said)}, a drawing: see it with preview_screenshot` : `${tag === "svg" || tag === "img" ? "image" : tag} ${quoted(said)}`);
      }
      if (tag === "iframe" || tag === "frame") {
        let doc = null;
        try {
          doc = el.contentDocument;
        } catch {}
        flush(depth);
        if (!doc?.body) return put(depth, `frame ${quoted(el.src, 200)}: from another site, out of reach of the preview tools (preview_screenshot shows it)`);
        put(depth, `frame ${quoted(el.src, 200)}:`);
        inside(doc.body, depth + 1);
        return flush(depth + 1);
      }
      if (/^h[1-6]$/.test(tag)) return marked(el, depth, `heading ${tag[1]}`);
      if (tag === "li") return marked(el, depth, "-");
      if (tag === "tr") return marked(el, depth, "row", true);
      const role = el.getAttribute("role");
      const box = BOX_ROLES.includes(role) ? role : BOXES[tag];
      if (box) {
        flush(depth);
        const [at, before] = [lines.length, size];
        const label = squash(el.getAttribute("aria-label")) || (tag === "fieldset" ? squash(el.querySelector("legend")?.textContent) : "");
        put(depth, `${box}${label ? ` ${quoted(label)}` : ""}:`);
        inside(el, depth + 1);
        flush(depth + 1);
        if (!cut && lines.length === at + 1) {
          lines.pop();
          size = before;
        }
        return;
      }
      if (flat) {
        run += tag === "td" || tag === "th" ? (squash(run) ? " | " : "") : " ";
        return inside(el, depth, flat);
      }
      const apart = !/^(inline|contents|ruby)/.test(style.display);
      if (apart) flush(depth);
      else if (style.display.startsWith("inline-")) run += " ";
      inside(el, depth);
      if (apart) flush(depth);
    };
    if (root) one(root, 0);
    flush(0);
    if (!lines.length) lines.push(root ? "Nothing visible there" : "The page is empty");
    if (cut) lines.push(`Cut at ${MOST} characters: pass the ref or a CSS selector of one part to read the rest`);
    return lines.join("\n");
  };

  const aim = (el) => {
    if (el.localName === "select" || el.localName === "option") fail(`Choose an option of the ${told(el.closest("select") ?? el)} with preview_fill`);
    if (type(el) === "file") fail(`Only the user can pick a file for the ${told(el)}`);
    usable(el);
    if (args.fold && !folds(el)) fail(`The ${told(el)} changed: nothing was clicked`);
    el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    const r = [...el.getClientRects()].find((r) => r.width >= 1 && r.height >= 1);
    if (!r) fail(`The ${told(el)} has no size on the page, so it cannot be clicked`);
    const view = el.ownerDocument.defaultView;
    const mid = (a, b, most) => (Math.max(a, 0) + Math.min(b, most)) / 2;
    let [x, y] = [mid(r.left, r.right, view.innerWidth), mid(r.top, r.bottom, view.innerHeight)];
    const hit = el.getRootNode().elementFromPoint(x, y);
    if (!hit) fail(`The ${told(el)} is outside the page's visible area and cannot be scrolled to`);
    if (!el.contains(hit) && (args.site || !hit.contains(el)) && hit.closest("label")?.control !== el) fail(`The ${told(el)} is covered by ${short(`<${hit.localName}${hit.id ? ` id=${hit.id}` : ""}> ${words(hit)}`)}`);
    mark(el);
    [nova.hit, nova.missed] = [false, false];
    const land = (e) => {
      nova.hit = true;
      if (!args.site || [el, ...(el.labels ?? [])].some((t) => e.composedPath().includes(t))) return;
      nova.missed = true;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    for (const k of ["pointerdown", "mousedown", "mouseup", "click"]) view.addEventListener(k, land, { capture: true, once: true });
    for (let f = view.frameElement; f; f = f.ownerDocument.defaultView.frameElement) {
      const at = f.getBoundingClientRect();
      (x += at.left + f.clientLeft), (y += at.top + f.clientTop);
    }
    return { x, y, said: `Clicked the ${told(el)}` };
  };

  const send = (el, name, init) => el.dispatchEvent(new (name === "input" ? InputEvent : Event)(name, { bubbles: true, composed: name === "input", ...init }));
  const press = (el) => ["keydown", "keypress", "keyup"].forEach((k) => el.dispatchEvent(new KeyboardEvent(k, { key: "Enter", code: "Enter", keyCode: 13, which: 13, bubbles: true, cancelable: true, composed: true })));
  const paste = async (el, text) => {
    await new Promise((done) => setTimeout(done, 50));
    const data = new DataTransfer();
    data.setData("text/plain", text);
    if (el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true, composed: true }))) el.ownerDocument.execCommand("insertText", false, text);
    await new Promise((done) => setTimeout(done, 50));
  };
  const fill = async (el) => {
    const value = args.value;
    const text = value === undefined || value === null ? fail("Pass a value to fill in") : String(value);
    usable(el);
    if (el.readOnly) fail(`The ${told(el)} is read-only`);
    const name = told(el);
    let said = `Filled the ${name}`;
    el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    mark(el);
    if (ticks(el)) {
      if (!["true", "false"].includes(text)) fail(`The ${name} takes true or false`);
      if (el.checked !== (text === "true")) el.click();
      if (el.checked !== (text === "true")) fail(`The ${name} stayed ${el.checked ? "on" : "off"}${el.type === "radio" ? ": pick another one of its group instead" : ": the page refused the change"}`);
      said = `The ${name} is ${el.checked ? "on" : "off"}`;
    } else if (el.localName === "select") {
      const options = [...el.options];
      const pick = options.find((o) => o.value === text) ?? options.find((o) => squash(o.label) === squash(text));
      if (!pick) fail(`The ${name} has no option ${quoted(text)}. It has ${options.slice(0, 25).map(choice).join(", ")}`);
      if (off(pick) || pick.parentElement.disabled) fail(`The option ${choice(pick)} is disabled`);
      el.focus();
      options.forEach((o) => (o.selected = o === pick));
      send(el, "input");
      send(el, "change");
      said = `Chose ${choice(pick)} in the ${name}`;
    } else if (typed(el)) {
      el.focus();
      el.value = text;
      const kept = el.value;
      send(el, "input", { inputType: "insertText", data: text });
      send(el, "change");
      if (secret(el)) {
        if (el.value !== text) fail(`The ${name} did not keep the value`);
      } else if (!kept && text) fail(`The ${name} did not accept ${quoted(text)}${{ date: ": use YYYY-MM-DD", time: ": use HH:MM", "datetime-local": ": use YYYY-MM-DDTHH:MM", month: ": use YYYY-MM", week: ": use YYYY-W01", number: ": use digits" }[el.type] ?? ""}`);
      else if (el.value !== text) said += `; it now holds ${quoted(el.value, 200)}`;
    } else if (el.isContentEditable) {
      const doc = el.ownerDocument;
      el.focus();
      doc.defaultView.getSelection().selectAllChildren(el);
      if (text) await paste(el, text);
      else doc.execCommand("delete");
      if (squash(el.textContent) !== squash(text) && squash(el.innerText) !== squash(text)) said += `; it now holds ${quoted(el.innerText, 200)}`;
    } else if (type(el) === "file") fail(`Only the user can pick a file for the ${name}`);
    else fail(`The ${name} is not a field: use preview_click`);
    if (args.submit === true) {
      const form = el.form ?? el.closest("form");
      if (!form) press(el);
      else {
        const button = [...form.elements].find((b) => b.type === "submit" || b.type === "image");
        if (button && off(button)) fail(`${said}, but the form was not sent: its ${told(button)} is disabled`);
        const wrong = form.noValidate || button?.formNoValidate ? null : [...form.elements].find((f) => f.willValidate && !f.validity.valid);
        if (wrong) fail(`${said}, but the form was not sent: the ${told(wrong)} says ${quoted(wrong.validationMessage)}`);
        form.requestSubmit(button ?? null);
      }
      said += " and submitted";
    }
    return { said };
  };

  const insert = async () => {
    const box = nova.box?.deref();
    if (!box?.isConnected || !box.ownerDocument.defaultView || !visible(box)) fail("Click a text box first");
    if (secret(box) || !(typed(box) || box.isContentEditable) || off(box) || box.readOnly) fail("The box you clicked last takes no text");
    const [doc, root] = [box.ownerDocument, box.getRootNode()];
    const held = () => (typed(box) ? box.value : box.innerText).replace(/\s+/g, "");
    const [before, want] = [held(), args.text.replace(/\s+/g, "")];
    if (!box.contains(root.activeElement)) box.focus({ preventScroll: true });
    if (!typed(box)) {
      const at = root.getSelection?.() ?? doc.getSelection();
      if (!at.rangeCount || !box.contains(at.anchorNode)) {
        at.selectAllChildren(box);
        at.collapseToEnd();
      }
    }
    mark(box);
    if (typed(box)) doc.execCommand("insertText", false, args.text);
    else await paste(box, args.text);
    for (let i = 0; i < 20; i++) {
      await new Promise((done) => setTimeout(done, 50));
      const now = held();
      if (now !== before && now.includes(want)) return {};
    }
    fail("The box did not take the whole draft: check it, or use Copy");
  };

  if (document.readyState === "loading") await new Promise((done) => document.addEventListener("DOMContentLoaded", done, { once: true }));
  try {
    if (args.host !== undefined && location.host !== args.host) fail("The page went on to another site meanwhile, so nothing was read or done there: try again");
    if (["look", "aim", "fill"].includes(op) && nova.markup?.on()) fail("The user is marking up this page, so nothing was done there: try again in a moment");
    if (op === "clear") return void nova.mark?.remove() ?? {};
    if (op === "look") return look(find());
    if (op === "read") return { said: read(args.ref || args.selector ? find() : document.body) };
    if (op === "aim") return aim(find());
    if (op === "fill") return await fill(find());
    if (op === "insert") return await insert();
    await new Promise((done) => setTimeout(done, 150));
    return { hit: nova.hit, missed: nova.missed };
  } catch (e) {
    return { why: e?.why ?? String(e) };
  }
}
