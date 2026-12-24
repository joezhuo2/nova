async function (args) {
  if (document.readyState === "loading") await new Promise((done) => document.addEventListener("DOMContentLoaded", done, { once: true }));
  const nova = (globalThis.nova ??= { next: 0, refs: new Map(), ids: new WeakMap() });

  const start = () => {
    const say = (op, more) => globalThis.novaMark(JSON.stringify({ op, ...more }));
    const squash = (s) => String(s ?? "").replace(/\s+/g, " ").trim();
    const short = (s, most) => ((s = squash(s)), s.length > most ? `${s.slice(0, most - 1)}…` : s);
    const styled = (el) => el.ownerDocument.defaultView.getComputedStyle(el);
    const above = (el) => el.assignedSlot ?? el.parentElement ?? el.getRootNode().host ?? null;
    const secret = (name) => /value|checked|selected|nonce|srcdoc|^on/i.test(name);
    const wide = () => visualViewport.width * visualViewport.scale;
    const tall = () => visualViewport.height * visualViewport.scale;
    const closest = (a, low, high) => Math.max(low, Math.min(a, high));
    const make = (tag, name, words) => {
      const el = document.createElement(tag);
      el.className = name;
      if (words) el.textContent = words;
      return el;
    };
    const inner = (el) => {
      try {
        return /^i?frame$/.test(el.localName) ? el.contentDocument : null;
      } catch {
        return null;
      }
    };
    const corner = (frame) => {
      const [at, s] = [frame.getBoundingClientRect(), styled(frame)];
      return { x: at.left + frame.clientLeft + parseFloat(s.paddingLeft), y: at.top + frame.clientTop + parseFloat(s.paddingTop) };
    };

    const host = document.createElement("div");
    for (const [k, v] of Object.entries({ all: "initial", display: "block", position: "fixed", inset: "0 auto auto 0", width: "0", height: "0", margin: "0", padding: "0", border: "0", overflow: "visible", background: "none", "z-index": "2147483647" })) host.style.setProperty(k, v, "important");
    host.popover = "manual";
    const root = host.attachShadow({ mode: "closed" });
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(`
      * { box-sizing: border-box; margin: 0; font: 13px/20px "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; }
      .all { --card: #1b1d24; --edge: #ffffff24; --text: #eceef4; --dim: #a5a7ad; --soft: #ffffff14; --softer: #ffffff24; --go: #a24e19; --goer: #b85a1f; color: var(--text); color-scheme: dark; }
      .all.light { --card: #ffffff; --edge: #0000001f; --text: #1a1c22; --dim: #5c5f68; --soft: #0000000d; --softer: #0000001a; color-scheme: light; }
      .all.hush { visibility: hidden; }
      .shield { position: fixed; inset: 0; cursor: crosshair; touch-action: pan-x pan-y; }
      .ring, .tag, .pin, .box { position: fixed; left: 0; top: 0; }
      .ring { border: 2px solid var(--ring); border-radius: 4px; pointer-events: none; opacity: 0; transition: opacity 100ms ease-out; }
      .tag { max-width: min(320px, calc(100vw - 16px)); height: 24px; padding: 2px 8px; border-radius: 6px; background: var(--pin); color: #fff; font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; pointer-events: none; opacity: 0; transition: opacity 100ms ease-out; }
      .shown { opacity: 1; }
      .glide { transition: opacity 100ms ease-out, transform 90ms ease-out, width 90ms ease-out, height 90ms ease-out; }
      .pin { min-width: 24px; height: 24px; padding: 0 4px; border: 2px solid #fff; border-radius: 12px; background: var(--pin); color: #fff; font-size: 12px; line-height: 16px; font-weight: 600; text-align: center; cursor: pointer; box-shadow: 0 2px 6px #0006; animation: in 140ms ease-out; }
      .pin:hover { filter: brightness(1.15); }
      .pin:active { filter: brightness(0.9); }
      .pin[hidden], .box[hidden], .shield[hidden] { display: none; }
      .box { width: min(280px, calc(100vw - 16px)); padding: 8px; border: 1px solid var(--edge); border-radius: 12px; background: var(--card); box-shadow: 0 8px 28px #0006; animation: in 120ms ease-out; }
      textarea { display: block; width: 100%; min-height: 60px; max-height: 136px; padding: 8px; border: 0; border-radius: 7px; background: var(--soft); color: var(--text); caret-color: currentColor; resize: none; outline: none; field-sizing: content; overflow-wrap: anywhere; scrollbar-width: thin; }
      textarea::placeholder { color: var(--dim); opacity: 1; }
      .row { display: flex; gap: 8px; margin-top: 8px; }
      .row span { flex: 1; }
      .row button { height: 28px; padding: 0 12px; border: 0; border-radius: 7px; background: var(--soft); color: var(--text); cursor: pointer; transition: background 100ms ease-out; }
      .row button[hidden] { display: none; }
      .row button:hover { background: var(--softer); }
      .row button.go { background: var(--go); color: #fff; }
      .row button.go:hover { background: var(--goer); }
      .row button:active { filter: brightness(0.9); }
      .row button:disabled { background: var(--soft); color: var(--dim); cursor: default; filter: none; }
      button:focus-visible, textarea:focus-visible { outline: 2px solid var(--ring); outline-offset: 1px; }
      @keyframes in { from { opacity: 0; scale: 0.94; } }
      @media (prefers-reduced-motion: reduce) { * { animation: none !important; transition: none !important; } }
    `);
    root.adoptedStyleSheets = [sheet];
    const all = make("div", "all");
    const shield = make("div", "shield");
    const ring = make("div", "ring");
    const tag = make("div", "tag");
    const spots = make("div", "spots");
    const box = make("div", "box");
    const field = make("textarea", "note");
    const row = make("div", "row");
    const [drop, cancel, go] = [make("button", "drop", "Remove"), make("button", "cancel", "Cancel"), make("button", "go", "Add")];
    field.placeholder = "What should change here?";
    field.maxLength = 2000;
    field.setAttribute("aria-label", "Note on this element");
    row.append(drop, make("span", ""), cancel, go);
    box.append(field, row);
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-label", "Note");
    [shield.hidden, box.hidden] = [true, true];
    all.append(shield, ring, tag, spots, box);
    root.append(all);

    const pins = new Map();
    const elements = new Map();
    let [on, over, at, open, good, typing, due, hushed] = [false, null, null, null, "", false, 0, 0];

    const place = (el) => {
      const r = el.getBoundingClientRect();
      let [x, y, w, h] = [r.left, r.top, r.width, r.height];
      let [l, t, rr, b] = [x, y, x + w, y + h];
      const cut = (x0, y0, x1, y1) => ([l, t, rr, b] = [Math.max(l, x0), Math.max(t, y0), Math.min(rr, x1), Math.min(b, y1)]);
      for (let now = el; now; ) {
        for (let fixed = styled(now).position === "fixed", up = above(now); up; up = above(up)) {
          const s = styled(up);
          if (!fixed && !["html", "body"].includes(up.localName) && s.overflow !== "visible" && s.display !== "contents") {
            const c = up.getBoundingClientRect();
            cut(c.left, c.top, c.right, c.bottom);
          }
          fixed ||= s.position === "fixed";
        }
        const view = now.ownerDocument.defaultView;
        cut(0, 0, view.innerWidth, view.innerHeight);
        now = view === globalThis.top ? null : view.frameElement;
        if (now) {
          const c = corner(now);
          [x, y, l, t, rr, b] = [x + c.x, y + c.y, l + c.x, t + c.y, rr + c.x, b + c.y];
        }
      }
      return { x, y, w, h, l, t, r: rr, b, seen: rr > l && b > t };
    };

    const under = (x, y) => {
      let [scope, el] = [document, null];
      for (;;) {
        const got = scope.elementsFromPoint(x, y).find((e) => e !== host && e.getRootNode() === scope);
        if (!got) break;
        el = got;
        const doc = inner(el);
        if (el.shadowRoot) scope = el.shadowRoot;
        else if (doc?.body) {
          const c = corner(el);
          [x, y, scope] = [x - c.x, y - c.y, doc];
        } else break;
      }
      while (el?.ownerSVGElement) el = el.ownerSVGElement;
      return el;
    };

    const steady = (s) => /^[a-z][\w-]{0,59}$/i.test(s) && !/\d{4,}|^(css|sc|jsx|svelte|radix|headlessui|mui|ember)-|_[\w-]*\d[\w-]*$/i.test(s);
    const attr = (s) => `"${s.replace(/["\\]/g, "\\$&")}"`;
    const names = (el) => {
      const [kind, found] = [CSS.escape(el.localName), []];
      const id = el.getAttribute("id");
      if (id && steady(id)) found.push(`#${CSS.escape(id)}`);
      for (const k of ["data-testid", "data-test", "data-cy", "data-qa", "name", "aria-label", "placeholder", "alt", "title"]) {
        const v = el.getAttribute(k);
        if (v && v.length <= 60 && !/[\n\r]|\d{4,}/.test(v)) found.push(`${kind}[${k}=${attr(v)}]`);
      }
      const classes = [...el.classList].filter(steady).slice(0, 6).map((c) => `.${CSS.escape(c)}`);
      return [...found, ...classes.map((c) => kind + c), ...(classes.length > 1 ? [kind + classes.join("")] : []), kind];
    };
    const css = (el, scope) => {
      const sure = (s) => {
        const got = scope.querySelectorAll(s);
        return got.length === 1 && got[0] === el;
      };
      const own = names(el).find(sure);
      if (own) return own;
      let tail = "";
      for (let up = el; up; up = up.parentElement) {
        if (up !== el) {
          const head = names(up).find((n) => sure(`${n} > ${tail}`));
          if (head) return `${head} > ${tail}`;
        }
        const alike = [...(up.parentNode?.children ?? [])].filter((e) => e.localName === up.localName);
        const step = CSS.escape(up.localName) + (alike.length > 1 ? `:nth-of-type(${alike.indexOf(up) + 1})` : "");
        tail = tail ? `${step} > ${tail}` : step;
        if (sure(tail)) return tail;
      }
      return tail;
    };
    const trail = (el) => {
      const steps = [];
      for (let now = el; now; ) {
        const scope = now.getRootNode();
        const css_ = css(now, scope);
        const [from, out] = scope.host ? ["shadow", scope.host] : scope !== document ? ["frame", scope.defaultView?.frameElement] : ["", null];
        steps.unshift({ from, css: css_ });
        now = out;
      }
      return steps;
    };

    const FIELDS = "input,select,textarea,[contenteditable],[role=textbox]";
    const typed = (el) => el.isContentEditable || !!el.closest(FIELDS);
    const words = (el) => {
      if (typed(el)) return "";
      let said = "";
      const walk = el.ownerDocument.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      while (said.length < 400 && walk.nextNode()) {
        const up = walk.currentNode.parentElement;
        if (!up.closest("script,style,noscript,template") && !typed(up) && (up === el || up.checkVisibility())) said += (styled(up).display === "inline" ? "" : " ") + walk.currentNode.data;
      }
      return short(said, 200);
    };
    const html = (el) => {
      let out = "";
      const add = (n) => {
        if (out.length > 500) return;
        if (n.nodeType === 3) out += n.data.replace(/\s+/g, " ");
        if (n.nodeType !== 1) return;
        const kind = n.localName;
        out += `<${kind}${n.getAttributeNames().filter((a) => !secret(a)).map((a) => (n.getAttribute(a) ? ` ${a}="${short(n.getAttribute(a), 100)}"` : ` ${a}`)).join("")}>`;
        if (/^(input|img|br|hr|source|track|wbr|area|col|embed|link|meta)$/.test(kind)) return;
        if (n.childNodes.length) typed(n) || /^(script|style|template|noscript)$/.test(kind) ? (out += "…") : n.childNodes.forEach(add);
        out += `</${kind}>`;
      };
      add(el);
      return short(out, 500);
    };
    const ROLES = { a: "link", button: "button", select: "combobox", textarea: "textbox", nav: "navigation", main: "main", header: "banner", footer: "contentinfo", aside: "complementary", form: "form", dialog: "dialog", table: "table", img: "img", ul: "list", ol: "list", li: "listitem", h1: "heading", h2: "heading", h3: "heading", h4: "heading", h5: "heading", h6: "heading" };
    const LOOK = ["font-size", "font-weight", "color", "background-color", "padding", "margin", "border-radius", "display"];
    const title = (el) => `${el.localName}${el.getAttribute("id") ? `#${el.getAttribute("id")}` : ""}${[...el.classList].slice(0, 3).map((c) => `.${c}`).join("")}`;

    const holds = (el) => {
      if (inner(el) === null && /^i?frame$/.test(el.localName)) return true;
      if (el.localName.includes("-") && !el.shadowRoot && !el.childElementCount) return true;
      if (el.localName === "input") return !/^(button|submit|reset|image|hidden)$/.test(el.type) && (/^(checkbox|radio|range|color)$/.test(el.type) || el.value !== "" || el.matches(":autofill"));
      if (el.localName === "select" || el.localName === "textarea") return el.value !== "";
      return (el.isContentEditable || el.getAttribute("role") === "textbox") && squash(el.textContent) !== "";
    };
    const bare = (scope, area) => {
      for (const el of scope.querySelectorAll("*")) {
        if (holds(el)) {
          const p = place(el);
          if (p.l < area.x + area.w && p.r > area.x && p.t < area.y + area.h && p.b > area.y) return false;
        }
        if (el.shadowRoot && !bare(el.shadowRoot, area)) return false;
        const doc = inner(el);
        if (doc && !bare(doc, area)) return false;
      }
      return true;
    };
    const area = (el) => {
      const p = place(el);
      if (!p.seen) return null;
      for (const pad of [8, 0]) {
        const [x, y] = [Math.max(0, p.l - pad), Math.max(0, p.t - pad)];
        const a = { x, y, w: Math.min(innerWidth, p.r + pad) - x, h: Math.min(innerHeight, p.b + pad) - y };
        if (bare(document, a)) return a;
      }
      return null;
    };
    const about = (el) => {
      const [p, s, steps] = [place(el), styled(el), trail(el)];
      return {
        steps, tag: el.localName, role: el.getAttribute("role") || ROLES[el.localName] || "", eid: el.getAttribute("id") ?? "", classes: [...el.classList].join(" "),
        name: title(el), text: words(el), html: html(el), at: [p.x, p.y, p.w, p.h, innerWidth, innerHeight].map(Math.round),
        look: LOOK.map((k) => [k, s.getPropertyValue(k)]),
      };
    };

    const put = (el, x, y) => (el.style.transform = `translate(${Math.round(x)}px, ${Math.round(y)}px)`);
    const outline = (el, glide) => {
      const p = el?.isConnected && el.ownerDocument.defaultView ? place(el) : null;
      const shown = !!p?.seen;
      for (const e of [ring, tag]) {
        e.classList.toggle("glide", glide && e.classList.contains("shown"));
        e.classList.toggle("shown", shown);
      }
      if (!shown) return;
      put(ring, p.x - 2, p.y - 2);
      [ring.style.width, ring.style.height] = [`${Math.round(p.w) + 4}px`, `${Math.round(p.h) + 4}px`];
      tag.textContent = short(title(el), 80);
      const top = p.t - 30 >= 4 ? p.t - 30 : p.b + 34 <= tall() ? p.b + 6 : p.t + 6;
      put(tag, closest(p.l, 8, Math.max(8, wide() - tag.offsetWidth - 8)), top);
    };
    const layout = () => {
      due = 0;
      const taken = [];
      for (const pin of pins.values()) {
        if (!pin.el.isConnected) {
          const next = pin.steps.length === 1 ? document.querySelectorAll(pin.steps[0].css) : [];
          if (next.length === 1) watch((pin.el = next[0]));
        }
        const p = pin.el.isConnected && pin.el.ownerDocument.defaultView && pin.el.checkVisibility() ? place(pin.el) : null;
        const shown = !!p?.seen;
        pin.dot.hidden = !shown || !pin.n;
        if (pin.dot.hidden) continue;
        const y = closest(p.t - 18, 2, tall() - 26);
        let x = closest(p.l - 18, 2, wide() - 26);
        while (taken.some((q) => Math.abs(q[0] - x) < 24 && Math.abs(q[1] - y) < 20)) x += 26;
        taken.push([x, y]);
        put(pin.dot, x, y);
      }
      if (open) {
        outline(open.el, false);
        const p = open.el.isConnected && open.el.ownerDocument.defaultView ? place(open.el) : null;
        const [w, h] = [box.offsetWidth, box.offsetHeight];
        if (p?.w || p?.h) {
          const low = p.b + (p.t < 34 ? 38 : 8);
          open.spot = [p.l, low + h <= tall() - 8 ? low : p.t - 40 - h >= 8 ? p.t - 40 - h : tall() - h - 8];
        }
        const [x, y] = open.spot ?? [8, 8];
        put(box, closest(x, 8, Math.max(8, wide() - w - 8)), closest(y, 8, Math.max(8, tall() - h - 8)));
      } else outline(on ? over : null, false);
    };
    const soon = () => (due ||= requestAnimationFrame(layout));

    const sizes = new ResizeObserver(soon);
    const changes = new MutationObserver(soon);
    const seen = new Set();
    const watch = (el) => {
      sizes.observe(el);
      for (let view = el.ownerDocument.defaultView; view; view = view === globalThis.top ? null : view.parent) {
        if (seen.has(view.document)) continue;
        seen.add(view.document);
        sizes.observe(view.document.documentElement);
        changes.observe(view.document, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "style", "hidden", "open"] });
        for (const k of ["scroll", "resize", "transitionend", "animationend", "load"]) view.addEventListener(k, soon, { capture: true, passive: true });
      }
    };
    const rest = () => {
      if (on || open || pins.size) return;
      sizes.disconnect();
      changes.disconnect();
      for (const doc of seen) for (const k of ["scroll", "resize", "transitionend", "animationend", "load"]) doc.defaultView?.removeEventListener(k, soon, { capture: true });
      seen.clear();
      removeEventListener("keydown", keys, true);
      cancelAnimationFrame(due);
      due = 0;
      host.remove();
    };
    const raise = () => {
      const modal = [...document.querySelectorAll(":modal")].pop() ?? document.documentElement;
      if (host.parentNode !== modal) modal.append(host);
      if (host.matches(":popover-open")) host.hidePopover();
      host.showPopover();
      addEventListener("keydown", keys, true);
      watch(document.documentElement);
    };

    const shut = () => {
      if (!open) return;
      [open, box.hidden, field.value, good] = [null, true, "", ""];
      over = null;
      rest();
      soon();
    };
    const ready = () => (go.disabled = !good.trim());
    const show = (el, pin) => {
      open = { el, pin, about: pin ? null : about(el) };
      [drop.hidden, go.textContent, field.value, good] = [!pin, pin ? "Save" : "Add", pin?.note ?? "", pin?.note ?? ""];
      box.hidden = false;
      raise();
      ready();
      layout();
      field.focus({ preventScroll: true });
      field.setSelectionRange(field.value.length, field.value.length);
    };
    const unhush = () => {
      clearTimeout(hushed);
      all.classList.remove("hush");
    };
    const save = async () => {
      const [note, now] = [good.trim(), open];
      if (!note || !now) return;
      if (now.pin) {
        now.pin.note = note;
        now.pin.dot.setAttribute("aria-label", `Note ${now.pin.n}: ${note}`);
        now.pin.dot.title = note;
        say("edit", { id: now.pin.id, note });
        return shut();
      }
      const id = Array.from(crypto.getRandomValues(new Uint32Array(3)), (n) => n.toString(36)).join("");
      const alive = now.el.isConnected && !!now.el.ownerDocument.defaultView;
      const told = alive ? about(now.el) : now.about;
      const pin = { id, el: now.el, note, n: 0, known: false, steps: told.steps, dot: make("button", "pin") };
      pin.dot.hidden = true;
      pin.dot.addEventListener("click", (e) => e.isTrusted && !busy() && show(pin.el, pin));
      pins.set(id, pin);
      elements.set(id, pin);
      spots.append(pin.dot);
      if (alive) watch(now.el);
      const shot = alive ? area(now.el) : null;
      shut();
      if (shot) {
        all.classList.add("hush");
        hushed = setTimeout(unhush, 1500);
        pin.shot = place(now.el);
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      }
      say("add", { id, note, ...told, shot, view: innerWidth });
    };
    const busy = () => {
      if (!open || good.trim() === (open.pin?.note ?? "")) return false;
      field.focus({ preventScroll: true });
      return true;
    };
    const leave = () => {
      say("off");
      turn(false);
    };
    const turn = (to) => {
      if (on === to) return;
      [on, over, shield.hidden] = [to, null, !to];
      if (to) raise();
      else rest();
      soon();
    };
    function keys(e) {
      if (!e.isTrusted || e.composedPath().includes(host)) return;
      if (e.key === "Escape" && (on || open)) open ? shut() : leave();
      else if (!on || !["Enter", " "].includes(e.key)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
    }

    const hover = (glide) => {
      const el = at ? under(...at) : null;
      if (open || (glide && el === over)) return;
      over = el;
      outline(el, glide);
    };
    shield.addEventListener("pointermove", (e) => {
      if (!e.isTrusted) return;
      at = [e.clientX, e.clientY];
      hover(true);
    });
    shield.addEventListener("pointerleave", () => {
      at = null;
      if (!open) outline((over = null), false);
    });
    shield.addEventListener("click", (e) => {
      if (!e.isTrusted || busy()) return;
      const el = under(e.clientX, e.clientY);
      if (el) show(el, null);
    });
    shield.addEventListener("wheel", (e) => {
      if (!e.isTrusted || e.ctrlKey) return;
      const unit = e.deltaMode === 1 ? 20 : e.deltaMode === 2 ? innerHeight : 1;
      const [dx, dy] = e.shiftKey && !e.deltaX ? [e.deltaY * unit, 0] : [e.deltaX * unit, e.deltaY * unit];
      const room = (el, s) => {
        const free = (o) => /auto|scroll/.test(o);
        const [x, y] = [el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight];
        return (dy && free(s.overflowY) && (dy < 0 ? el.scrollTop > 0 : el.scrollTop < y - 1)) || (dx && free(s.overflowX) && (dx < 0 ? el.scrollLeft > 0 : el.scrollLeft < x - 1));
      };
      for (let el = under(e.clientX, e.clientY); el; ) {
        const page = el === el.ownerDocument.scrollingElement;
        if (!page && room(el, styled(el))) {
          e.preventDefault();
          return el.scrollBy({ left: dx, top: dy, behavior: "instant" });
        }
        if (page && el.ownerDocument !== document) {
          const was = [el.scrollLeft, el.scrollTop];
          el.scrollBy({ left: dx, top: dy, behavior: "instant" });
          if (was[0] !== el.scrollLeft || was[1] !== el.scrollTop) return e.preventDefault();
        }
        const view = el.ownerDocument.defaultView;
        el = above(el) ?? (view === globalThis.top ? null : view.frameElement);
      }
    }, { passive: false });
    for (const k of ["mousedown", "contextmenu", "dblclick", "auxclick", "dragstart"]) shield.addEventListener(k, (e) => e.preventDefault());
    spots.addEventListener("mousedown", (e) => e.preventDefault());

    field.addEventListener("beforeinput", (e) => (typing = e.isTrusted));
    field.addEventListener("input", () => {
      if (typing) good = field.value;
      else field.value = good;
      typing = false;
      ready();
      layout();
    });
    box.addEventListener("keydown", (e) => {
      if (!e.isTrusted || e.isComposing) return;
      if (e.key === "Escape") shut();
      else if (e.key === "Enter" && !e.shiftKey && e.target === field) save();
      else if (e.key === "Tab") {
        const stops = [field, drop, cancel, go].filter((b) => !b.hidden && !b.disabled);
        const next = stops.indexOf(root.activeElement) + (e.shiftKey ? -1 : 1);
        stops[(next + stops.length) % stops.length].focus();
      } else return;
      e.preventDefault();
    });
    go.addEventListener("click", (e) => e.isTrusted && save());
    cancel.addEventListener("click", (e) => e.isTrusted && shut());
    drop.addEventListener("click", (e) => {
      if (!e.isTrusted || !open?.pin) return;
      const { id, dot } = open.pin;
      pins.delete(id);
      dot.remove();
      say("remove", { id });
      shut();
    });
    for (const k of ["keydown", "keyup", "keypress", "beforeinput", "input", "paste", "copy", "cut", "pointerdown", "pointerup", "pointermove", "pointerover", "pointerout", "mousedown", "mouseup", "mousemove", "mouseover", "mouseout", "click", "dblclick", "auxclick", "contextmenu", "wheel", "touchstart", "touchmove", "touchend", "focusin", "focusout", "compositionstart", "compositionupdate", "compositionend"]) root.addEventListener(k, (e) => e.stopPropagation(), { passive: true });

    const same = (id) => {
      unhush();
      const pin = elements.get(id);
      const [was, now] = [pin?.shot, pin?.el.isConnected && pin.el.ownerDocument.defaultView ? place(pin.el) : null];
      return !!was && !!now && ["x", "y", "w", "h"].every((k) => Math.abs(was[k] - now[k]) < 1);
    };
    const update = (to) => {
      all.classList.toggle("light", to.light);
      all.style.setProperty("--ring", to.ring);
      all.style.setProperty("--pin", to.pin);
      const listed = new Map(to.pins.map((p) => [p.id, p]));
      for (const [id, pin] of pins) {
        if (listed.has(id) || !pin.known) continue;
        pins.delete(id);
        pin.dot.remove();
        if (open?.pin === pin) shut();
      }
      for (const [id, p] of listed) {
        const pin = pins.get(id) ?? elements.get(id);
        if (!pin) continue;
        if (!pins.has(id)) {
          pins.set(id, pin);
          spots.append(pin.dot);
          raise();
        }
        [pin.known, pin.n, pin.note] = [true, p.n, p.note];
        pin.dot.textContent = p.n;
        pin.dot.title = p.note;
        pin.dot.setAttribute("aria-label", `Note ${p.n}: ${p.note}`);
      }
      if (to.on !== on) turn(to.on);
      rest();
      soon();
    };
    return { update, same, on: () => on };
  };

  nova.markup ??= start();
  if (args.done) return { same: nova.markup.same(args.done) };
  nova.markup.update(args);
  return {};
}
