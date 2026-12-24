async function (args) {
  if (document.readyState === "loading") await new Promise((done) => document.addEventListener("DOMContentLoaded", done, { once: true }));
  if (document.documentElement?.namespaceURI !== "http://www.w3.org/1999/xhtml") return { why: "This kind of page cannot be marked up" };
  const nova = (globalThis.nova ??= { next: 0, refs: new Map(), ids: new WeakMap() });

  const start = () => {
    const say = (op, more) => globalThis.novaMark(JSON.stringify({ op, ...more }));
    const fits = (more) => new TextEncoder().encode(JSON.stringify(more)).length < 60000;
    const squash = (s) => String(s ?? "").replace(/\s+/g, " ").trim();
    const short = (s, most) => ((s = squash(String(s ?? "").slice(0, most * 20))), s.length > most ? `${s.slice(0, most - 1)}…` : s);
    const styled = (el) => el.ownerDocument.defaultView.getComputedStyle(el);
    const above = (el) => el.assignedSlot ?? el.parentElement ?? el.getRootNode().host ?? null;
    const secret = (name) => /value|checked|selected|nonce|srcdoc|^on|passw|pwd|passcode|passphrase|secret|token|credential|api-?key|auth|csrf|xsrf|session|otp|cvv|cvc|card-?n|iban|ssn/i.test(name);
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
      const [kx, ky] = [at.width / frame.offsetWidth || 1, at.height / frame.offsetHeight || 1];
      return { x: at.left + (frame.clientLeft + parseFloat(s.paddingLeft)) * kx, y: at.top + (frame.clientTop + parseFloat(s.paddingTop)) * ky, kx, ky };
    };
    const bent = (el) => {
      for (let up = el; up; up = above(up)) {
        const s = styled(up);
        if (s.rotate !== "none" || s.perspective !== "none" || s.offsetPath !== "none" || s.zoom !== "1") return true;
        const m = new DOMMatrixReadOnly(s.transform);
        if (!m.is2D || m.b || m.c) return true;
      }
      return false;
    };

    const host = document.createElement("div");
    for (const [k, v] of Object.entries({ all: "initial", display: "block", position: "fixed", inset: "0 auto auto 0", width: "0", height: "0", margin: "0", padding: "0", border: "0", overflow: "visible", background: "none", "z-index": "2147483647" })) host.style.setProperty(k, v, "important");
    host.popover = "manual";
    const root = host.attachShadow({ mode: "closed" });
    const TONES = `
      * { box-sizing: border-box; margin: 0; font: 13px/20px "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; }
      .all { --card: #1b1d24; --edge: #ffffff24; --text: #eceef4; --dim: #a5a7ad; --soft: #ffffff14; --softer: #ffffff24; --go: #a24e19; --goer: #b85a1f; color: var(--text); color-scheme: dark; }
      .all.light { --card: #ffffff; --edge: #0000001f; --text: #1a1c22; --dim: #5c5f68; --soft: #0000000d; --softer: #0000001a; color-scheme: light; }
      button:focus-visible, textarea:focus-visible { outline: 2px solid var(--ring); outline-offset: 1px; }
      @media (prefers-reduced-motion: reduce) { * { animation: none !important; transition: none !important; } }`;
    const OUTER = `
      .all.hush { opacity: 0; }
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
      .box { border: 1px solid var(--edge); border-radius: 12px; background: var(--card); box-shadow: 0 8px 28px #0006; animation: in 120ms ease-out; }
      @keyframes in { from { opacity: 0; scale: 0.94; } }`;
    const INNER = `
      html, body { height: 100%; overflow: hidden; background: var(--card); }
      .pad { display: flex; flex-direction: column; gap: 8px; max-height: var(--most); padding: 8px; }
      textarea { display: block; flex: 0 1 auto; width: 100%; min-height: min(60px, max(36px, var(--most) - 52px - var(--said, 0px))); max-height: 136px; padding: 8px; border: 0; border-radius: 7px; background: var(--soft); color: var(--text); caret-color: currentColor; resize: none; outline: none; field-sizing: content; overflow-wrap: anywhere; scrollbar-width: thin; }
      textarea::placeholder { color: var(--dim); opacity: 1; }
      .full { flex: none; color: var(--dim); font-size: 12px; line-height: 16px; }
      .row { display: flex; flex: none; flex-wrap: wrap; justify-content: flex-end; gap: 8px; }
      .drop { margin-right: auto; }
      .pad:has(.full:not([hidden])) { --said: 24px; }
      .pad.tight { gap: 4px; padding: 4px; }
      .pad.tight textarea { min-height: 28px; padding: 4px 8px; }
      .row button { height: 28px; padding: 0 12px; border: 0; border-radius: 7px; background: var(--soft); color: var(--text); cursor: pointer; transition: background 100ms ease-out; }
      [hidden] { display: none !important; }
      .row button:hover { background: var(--softer); }
      .row button.go { background: var(--go); color: #fff; }
      .row button.go:hover { background: var(--goer); }
      .row button:active { filter: brightness(0.9); }
      .row button:disabled { background: var(--soft); color: var(--dim); cursor: default; filter: none; }`;
    const styles = (scope, view, rules) => {
      const sheet = new view.CSSStyleSheet();
      sheet.replaceSync(TONES + rules);
      scope.adoptedStyleSheets = [sheet];
    };
    styles(root, globalThis, OUTER);
    const all = make("div", "all");
    const shield = make("div", "shield");
    const ring = make("div", "ring");
    const tag = make("div", "tag");
    const spots = make("div", "spots");
    const box = make("iframe", "box");
    const pad = make("div", "pad");
    const field = make("textarea", "note");
    const full = make("div", "full");
    const row = make("div", "row");
    const [drop, cancel, go] = [make("button", "drop", "Remove"), make("button", "cancel", "Cancel"), make("button", "go", "Add")];
    const MOST = 2000;
    field.placeholder = "What should change here?";
    field.maxLength = MOST;
    field.setAttribute("aria-label", "Note on this element");
    full.setAttribute("role", "status");
    row.append(drop, cancel, go);
    pad.append(field, full, row);
    box.title = "Note";
    [shield.hidden, box.hidden, full.hidden] = [true, true, true];
    all.append(shield, ring, tag, spots, box);
    root.append(all);

    let look = { light: false, ring: "", pin: "" };
    const paint = () => {
      for (const el of [all, box.contentDocument?.documentElement]) {
        if (!el) continue;
        el.classList.add("all");
        el.classList.toggle("light", look.light);
        el.style.setProperty("--ring", look.ring);
        el.style.setProperty("--pin", look.pin);
      }
    };
    const dress = () => {
      const doc = box.contentDocument;
      if (!doc?.body) return false;
      if (pad.ownerDocument === doc && pad.isConnected) return true;
      const at = [field.selectionStart, field.selectionEnd];
      styles(doc, doc.defaultView, INNER);
      doc.body.replaceChildren(pad);
      doc.addEventListener("keydown", pressed);
      paint();
      if (open) {
        field.focus({ preventScroll: true });
        field.setSelectionRange(...at);
      }
      return true;
    };
    box.addEventListener("load", () => dress() && layout());

    const pins = new Map();
    const elements = new Map();
    let [on, over, at, open, due, hushed, fights, holding, beaten] = [false, null, null, null, 0, 0, [], false, false];
    const moving = () => CSS.supports("selector(:active-view-transition)") && document.documentElement.matches(":active-view-transition");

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
          [x, y, w, h] = [c.x + x * c.kx, c.y + y * c.ky, w * c.kx, h * c.ky];
          [l, t, rr, b] = [c.x + l * c.kx, c.y + t * c.ky, c.x + rr * c.kx, c.y + b * c.ky];
        }
      }
      return { x, y, w, h, l, t, r: rr, b, seen: rr > l && b > t };
    };

    const under = (x, y) => {
      let [scope, el] = [document, null];
      all.style.pointerEvents = "none";
      for (;;) {
        const got = scope.elementFromPoint(x, y);
        if (!got || got === host || got.getRootNode() !== scope) break;
        el = got;
        const doc = inner(el);
        if (el.shadowRoot) scope = el.shadowRoot;
        else if (doc?.body) {
          const c = corner(el);
          [x, y, scope] = [(x - c.x) / c.kx, (y - c.y) / c.ky, doc];
        } else break;
      }
      all.style.pointerEvents = "";
      while (el?.ownerSVGElement) el = el.ownerSVGElement;
      return el;
    };

    const steady = (s) => /^[a-z][\w-]{0,59}$/i.test(s) && !/\d{4,}|^(css|sc|jsx|svelte|radix|headlessui|mui|ember)-|_[\w-]*\d[\w-]*$/i.test(s);
    const attr = (s) => `"${s.replace(/["\\]/g, "\\$&")}"`;
    const kindly = (el) => (el.localName.length > 60 ? "*" : CSS.escape(el.localName));
    const names = (el) => {
      const [kind, found] = [kindly(el), []];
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
        const kind = kindly(up);
        const alike = [...(up.parentNode?.children ?? [])].filter((e) => kind === "*" || e.localName === up.localName);
        const step = kind + (alike.length > 1 ? `:nth-${kind === "*" ? "child" : "of-type"}(${alike.indexOf(up) + 1})` : "");
        tail = tail ? `${step} > ${tail}` : step;
        if (sure(tail)) return tail;
        if (tail.length > 500) return `… > ${tail}`;
      }
      return tail;
    };
    const trail = (el) => {
      const steps = [];
      for (let now = el; now; ) {
        const scope = now.getRootNode();
        const [from, out] = scope.host ? ["shadow", scope.host] : scope !== document ? ["frame", scope.defaultView?.frameElement] : ["", null];
        steps.unshift({ from, css: css(now, scope) });
        now = out;
      }
      return steps.slice(-12);
    };

    const FIELDS = "input,select,textarea,[contenteditable],[role=textbox],[role=combobox],[role=searchbox],[role=spinbutton]";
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
      if (/^(i?frame|object|embed|fencedframe)$/.test(el.localName)) return !inner(el);
      if (el.localName === "input") return !/^(button|submit|reset|image|hidden)$/.test(el.type) && (/^(checkbox|radio|range|color)$/.test(el.type) || el.value !== "" || el.validity.badInput || el.matches(":autofill"));
      if (el.localName === "select" || el.localName === "textarea") return el.value !== "";
      return (el.isContentEditable || /^(textbox|combobox|searchbox|spinbutton)$/.test(el.getAttribute("role"))) && squash(el.textContent) !== "";
    };
    const spills = (el, area) => {
      const said = [...el.childNodes].filter((n) => n.nodeType === 3 && n.data.trim());
      if (!said.length || !(el.isContentEditable || el.closest("[role=textbox],[role=combobox],[role=searchbox],[role=spinbutton]"))) return false;
      let [l, t, r, b, loose] = [-Infinity, -Infinity, Infinity, Infinity, ""];
      for (let up = el; up; up = above(up)) {
        const s = styled(up);
        if (loose === "absolute" && s.position !== "static") loose = "";
        if (!loose && !/^(inline|contents|table-(row|column).*)$/.test(s.display) && !["html", "body"].includes(up.localName)) {
          const c = up.getBoundingClientRect();
          const cuts = (o) => o !== "visible" && (o !== "clip" || s.overflowClipMargin === "0px");
          if (cuts(s.overflowX)) [l, r] = [Math.max(l, c.left), Math.min(r, c.right)];
          if (cuts(s.overflowY)) [t, b] = [Math.max(t, c.top), Math.min(b, c.bottom)];
        }
        if (loose !== "fixed" && /^(absolute|fixed)$/.test(s.position)) loose = s.position;
      }
      const range = el.ownerDocument.createRange();
      return said.some((n) => {
        range.selectNode(n);
        return [...range.getClientRects()].some((c) => {
          let [x0, y0, x1, y1] = [Math.max(l, c.left - 4), Math.max(t, c.top - 4), Math.min(r, c.right + 4), Math.min(b, c.bottom + 4)];
          if (x1 <= x0 || y1 <= y0) return false;
          for (let view = el.ownerDocument.defaultView; view !== globalThis.top; view = view.parent) {
            const f = corner(view.frameElement);
            [x0, y0, x1, y1] = [f.x + x0 * f.kx, f.y + y0 * f.ky, f.x + x1 * f.kx, f.y + y1 * f.ky];
          }
          return x0 < area.x + area.w && x1 > area.x && y0 < area.y + area.h && y1 > area.y;
        });
      });
    };
    const bare = (scope, area) => {
      const meets = (el) => {
        const p = place(el);
        return !area || (p.w > 0 && p.h > 0 && p.x < area.x + area.w && p.x + p.w > area.x && p.y < area.y + area.h && p.y + p.h > area.y);
      };
      for (const el of scope.querySelectorAll("*")) {
        if ((holds(el) && meets(el)) || (area && spills(el, area))) return false;
        if (el.shadowRoot && !bare(el.shadowRoot, area)) return false;
        const doc = inner(el);
        if (doc && (!area || meets(el)) && !bare(doc, area && !bent(el) ? area : null)) return false;
      }
      return true;
    };
    const area = (el) => {
      const [p, v] = [place(el), visualViewport];
      if (moving()) return null;
      for (let up = el.ownerDocument.defaultView.frameElement; up; up = up.ownerDocument.defaultView.frameElement) if (bent(up)) return null;
      for (const pad of [8, 0]) {
        const [x, y] = [Math.max(v.offsetLeft, p.l - pad), Math.max(v.offsetTop, p.t - pad)];
        const a = { x, y, w: Math.min(v.offsetLeft + v.width, p.r + pad) - x, h: Math.min(v.offsetTop + v.height, p.b + pad) - y };
        if (p.seen && a.w > 0 && a.h > 0 && bare(document, a)) return a;
      }
      return null;
    };
    const KINDS = ["input", "select", "textarea", "iframe", "object", "embed", "contenteditable"];
    const census = () => {
      const found = KINDS.map(() => 0);
      const has = (s, i) => s.toLowerCase().includes(i < 6 ? `<${KINDS[i]}>` : KINDS[i]);
      const count = (top) => {
        const walk = document.createTreeWalker(top, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT | NodeFilter.SHOW_CDATA_SECTION | NodeFilter.SHOW_COMMENT);
        for (let n = top.nodeType === 1 ? top : walk.nextNode(); n; n = walk.nextNode()) {
          const tests = n.nodeType === 1 ? [...n.attributes].flatMap((a) => [a.localName, a.value]) : [n.data];
          KINDS.forEach((k, i) => (found[i] += n.localName === k || tests.some((s) => has(s, i)) ? 1 : 0));
          for (const more of [n === host ? root : n.shadowRoot, inner(n)?.documentElement]) if (more) count(more);
        }
      };
      count(document.documentElement);
      return KINDS.map((k, i) => [i < 6 ? `<${k}>` : k, found[i]]);
    };
    const about = (el) => {
      const [p, s, steps] = [place(el), styled(el), trail(el)];
      return {
        steps, tag: short(el.localName, 40), role: short(el.getAttribute("role") || ROLES[el.localName], 40), eid: short(el.getAttribute("id"), 80), classes: short(el.getAttribute("class"), 200),
        name: short(title(el), 80), text: words(el), html: html(el), at: [p.x, p.y, p.w, p.h, innerWidth, innerHeight].map(Math.round),
        look: LOOK.map((k) => [k, short(s.getPropertyValue(k), 60)]),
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
      cancelAnimationFrame(due);
      due = 0;
      keep();
      if (!host.isConnected) return;
      const taken = [];
      for (const pin of pins.values()) {
        if (!pin.el.isConnected) {
          const next = pin.css ? document.querySelectorAll(pin.css) : [];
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
      if (open && dress()) {
        outline(open.el, false);
        const p = open.el.isConnected && open.el.ownerDocument.defaultView ? place(open.el) : null;
        const v = visualViewport;
        const [left, top, right, low] = [v.offsetLeft + 8, v.offsetTop + 8, v.offsetLeft + v.width - 8, v.offsetTop + v.height - 8];
        const w = Math.max(96, Math.min(280, right - left));
        box.style.width = `${w}px`;
        pad.classList.toggle("tight", low - top < 116);
        pad.style.setProperty("--most", `${Math.max(88, low - top - 2)}px`);
        const h = pad.offsetHeight + 2;
        box.style.height = `${h}px`;
        if (p?.w || p?.h) {
          const under = p.b + (p.t < 34 ? 38 : 8);
          open.spot = [p.l, under + h <= low ? under : p.t - 40 - h >= top ? p.t - 40 - h : low - h];
        }
        const [x, y] = open.spot ?? [8, 8];
        put(box, closest(x, left, Math.max(left, right - w)), closest(y, top, Math.max(top, low - h)));
      } else outline(on ? over : null, false);
    };
    const soon = () => (due ||= requestAnimationFrame(layout));

    const sizes = new ResizeObserver(soon);
    const changes = new MutationObserver(soon);
    const seen = new Set();
    const MOVES = ["scroll", "resize", "transitionend", "animationend", "load"];
    const watch = (el) => {
      sizes.observe(el);
      for (let view = el.ownerDocument.defaultView; view; view = view === globalThis.top ? null : view.parent) {
        if (seen.has(view.document)) continue;
        seen.add(view.document);
        sizes.observe(view.document.documentElement);
        changes.observe(view.document, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "style", "hidden", "open"] });
        for (const k of MOVES) view.addEventListener(k, soon, { capture: true, passive: true });
      }
    };
    const rest = () => {
      if (on || open || (pins.size && !beaten)) return;
      sizes.disconnect();
      changes.disconnect();
      for (const doc of seen) for (const k of MOVES) doc.defaultView?.removeEventListener(k, soon, { capture: true });
      seen.clear();
      removeEventListener("keydown", keys, true);
      for (const k of STRAYS) removeEventListener(k, guard, true);
      document.removeEventListener("toggle", topped, true);
      removeEventListener("focusin", strayed, true);
      visualViewport.removeEventListener("scroll", soon);
      visualViewport.removeEventListener("resize", soon);
      cancelAnimationFrame(due);
      due = 0;
      host.remove();
    };
    const hold = () => {
      if (open && !holding && document.activeElement !== host) {
        holding = true;
        field.focus({ preventScroll: true });
        holding = false;
      }
    };
    const strayed = () => {
      hold();
      soon();
    };
    const STRAYS = ["pointerover", "pointermove", "pointerdown", "pointerup", "mousemove", "mousedown", "mouseup", "click", "dblclick", "auxclick", "contextmenu", "touchstart", "touchend", "wheel", "dragstart"];
    const pierced = (el) => {
      const [r, s] = [el.getBoundingClientRect(), shield.getBoundingClientRect()];
      const spots = [[r.left + r.width / 2, r.top + r.height / 2], ...[r.left + 3, r.right - 3].flatMap((x) => [[x, r.top + 3], [x, r.bottom - 3]])];
      return spots.some(([x, y]) => {
        const got = x < s.right && y < s.bottom ? document.elementFromPoint(x, y) : null;
        return !!got && got !== host;
      });
    };
    const covered = () => on && innerWidth > 0 && innerHeight > 0 && !moving() && (document.elementFromPoint(innerWidth / 2, innerHeight / 2) !== host || [...document.querySelectorAll(":popover-open")].some((el) => el !== host && pierced(el)));
    const modals = (scope) => [...scope.querySelectorAll("*")].flatMap((el) => [...(el.matches(":modal") ? [el] : []), ...(el.shadowRoot ? modals(el.shadowRoot) : [])]);
    const raise = () => {
      const over = document.querySelector(":modal") || covered() ? modals(document).reverse() : [];
      for (const to of [...over, document.documentElement]) {
        if (host.parentNode !== to) to.append(host);
        if (host.matches(":popover-open")) host.hidePopover();
        host.showPopover();
        if (!covered()) break;
      }
      if (open && dress()) hold();
      addEventListener("keydown", keys, true);
      for (const k of STRAYS) addEventListener(k, guard, { capture: true, passive: false });
      document.addEventListener("toggle", topped, true);
      addEventListener("focusin", strayed, true);
      visualViewport.addEventListener("scroll", soon);
      visualViewport.addEventListener("resize", soon);
      watch(document.documentElement);
    };
    const defend = () => {
      const now = performance.now();
      fights = [...fights.filter((t) => now - t < 2000), now];
      if (fights.length < 20) raise();
      if (fights.length < 20 && !covered()) return;
      beaten = true;
      if (open && field.value.trim()) save(false);
      shut();
      leave("This page keeps covering the notes, so marking up ended. Reload the page to try again");
      rest();
    };
    const keep = () => {
      if (beaten || (!on && !open && !pins.size)) return;
      if (moving()) return soon();
      const top = host.isConnected && host.matches(":popover-open") && host.checkVisibility();
      const lost = open && document.activeElement !== host;
      if (!top || lost || covered() || (!on && document.querySelector(":modal") && !host.parentNode.matches(":modal"))) defend();
    };
    const guard = (e) => {
      if (!on || !e.isTrusted || e.composedPath().includes(host)) return;
      const s = shield.getBoundingClientRect();
      if (s.width && (e.clientX >= s.right || e.clientY >= s.bottom)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (!moving() && document.elementFromPoint(e.clientX, e.clientY) !== host) defend();
    };
    const topped = (e) => {
      if (e.target !== host && e.newState === "open" && (on || open) && !moving()) {
        raise();
        keep();
      }
    };

    const half = () => {
      const [note, pin] = [field.value.trim(), open?.pin];
      const kept = !open || !note || note === pin?.note ? null : pin ? { op: "edit", id: pin.id, note } : { op: "add", id: open.id, note, ...open.about };
      if (kept && !fits(kept)) return;
      if (kept || open?.told) say("half", { half: kept });
      if (open) open.told = !!kept;
    };
    const shut = () => {
      if (!open) return;
      if (open.told) say("half", { half: null });
      [open, box.hidden, field.value, full.hidden] = [null, true, "", true];
      over = null;
      rest();
      soon();
    };
    const ready = () => (go.disabled = !field.value.trim());
    const fresh = () => Array.from(crypto.getRandomValues(new Uint32Array(3)), (n) => n.toString(36)).join("");
    const show = (el, pin) => {
      open = { el, pin, id: fresh(), about: pin ? null : about(el), told: false };
      [drop.hidden, go.textContent, field.value, full.hidden] = [!pin, pin ? "Save" : "Add", pin?.note ?? "", true];
      box.hidden = false;
      raise();
      ready();
      layout();
      if (!open) return;
      if (!dress()) {
        shut();
        return leave("This page does not allow notes on it");
      }
      field.focus({ preventScroll: true });
      field.setSelectionRange(field.value.length, field.value.length);
    };
    const unhush = () => {
      clearTimeout(hushed);
      all.classList.remove("hush");
    };
    const save = async (seen = true) => {
      const [note, now] = [field.value.trim(), open];
      if (!note || !now) return;
      const alive = now.el.isConnected && !!now.el.ownerDocument.defaultView;
      const told = !now.pin && alive ? about(now.el) : now.about;
      if (!now.pin && !fits({ note, ...told })) {
        [full.textContent, full.hidden] = ["This element is too large to describe, so the note was not added", false];
        return layout();
      }
      now.told = false;
      if (now.pin) {
        now.pin.note = note;
        now.pin.dot.setAttribute("aria-label", `Note ${now.pin.n}: ${note}`);
        now.pin.dot.title = note;
        say("edit", { id: now.pin.id, note });
        return shut();
      }
      const id = now.id;
      const pin = { id, el: now.el, note, n: 0, known: false, css: told.steps.length === 1 && !told.steps[0].css.startsWith("…") ? told.steps[0].css : "", dot: make("button", "pin") };
      pin.dot.hidden = true;
      pin.dot.addEventListener("click", (e) => e.isTrusted && !busy() && show(pin.el, pin));
      pins.set(id, pin);
      elements.set(id, pin);
      spots.append(pin.dot);
      if (alive) watch(now.el);
      const shot = alive && seen ? area(now.el) : null;
      shut();
      if (shot) {
        all.classList.add("hush");
        hushed = setTimeout(unhush, 1500);
        pin.shot = place(now.el);
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      }
      say("add", { id, note, ...told, shot: shot && { ...shot, x: shot.x - visualViewport.offsetLeft, y: shot.y - visualViewport.offsetTop }, view: innerWidth / visualViewport.scale });
    };
    const busy = () => {
      if (!open || field.value.trim() === (open.pin?.note ?? "")) return false;
      field.focus({ preventScroll: true });
      return true;
    };
    const leave = (why) => {
      say("off", { why });
      turn(false);
    };
    const turn = (to) => {
      if (on === to) return;
      [on, over, shield.hidden] = [to, null, !to];
      if (to) [beaten, fights] = [false, []];
      if (to) raise();
      else rest();
      soon();
    };
    function keys(e) {
      if (!e.isTrusted || e.composedPath().includes(host)) return;
      if (e.key === "Escape" && (on || open)) open ? shut() : leave();
      else if (open) field.focus({ preventScroll: true });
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

    field.addEventListener("paste", (e) => {
      const text = e.clipboardData?.getData("text/plain").replace(/\r\n?/g, "\n") ?? "";
      const cut = field.value.length - (field.selectionEnd - field.selectionStart) + text.length > MOST;
      full.textContent = cut ? "The paste was cut: a note holds 2,000 characters" : "";
    });
    field.addEventListener("input", () => {
      if (field.value.length < MOST) full.textContent = "";
      else full.textContent ||= "A note holds 2,000 characters";
      full.hidden = !full.textContent;
      ready();
      half();
      layout();
    });
    function pressed(e) {
      if (!e.isTrusted || e.isComposing) return;
      if (e.key === "Escape") shut();
      else if (e.key === "Enter" && !e.shiftKey && e.target === field) save();
      else if (e.key === "Tab") {
        const stops = [field, drop, cancel, go].filter((b) => !b.hidden && !b.disabled);
        const next = stops.indexOf(pad.ownerDocument.activeElement) + (e.shiftKey ? -1 : 1);
        stops[(next + stops.length) % stops.length].focus();
      } else return;
      e.preventDefault();
    }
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
      return !!was && !!now && !moving() && ["x", "y", "w", "h"].every((k) => Math.abs(was[k] - now[k]) < 1);
    };
    const update = (to) => {
      look = to;
      paint();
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
          if (!beaten) raise();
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
    return { update, same, census, on: () => on };
  };

  nova.markup ??= start();
  if (args.done) return { same: nova.markup.same(args.done), census: nova.markup.census() };
  nova.markup.update(args);
  return {};
}
