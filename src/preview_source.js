(steps) => {
  const cut = (s, most) => {
    let out = "";
    if (typeof s === "string") for (let i = 0; i < most && i < s.length; i++) out += s[i] === "\n" ? " " : s[i];
    return out;
  };
  try {
    let [scope, el] = [document, null];
    for (const css of steps) {
      el = scope?.querySelector(css);
      if (!el) return "";
      scope = el.shadowRoot ?? (/^i?frame$/.test(el.localName) ? el.contentDocument : null);
    }
    const said = (kind, name, file, line) => kind + "\n" + cut(name, 100) + "\n" + cut(file, 300) + "\n" + (typeof line === "number" && line > 0 && line < 1e9 ? line : "");
    const traced = (fiber) => {
      for (const [, url] of String(fiber._debugStack?.stack ?? "").matchAll(/(https?:\/\/[^\s()]+?)(?:\?[^\s():]*)?:\d+:\d+/g)) {
        if (/\.[cm]?[jt]sx?$/.test(url) && !/node_modules|\/_next\/|\/@/.test(url)) return decodeURI(new URL(url).pathname);
      }
    };
    for (let at = el, i = 0; at && i < 40; at = at.parentElement, i++) {
      if (at.__svelte_meta?.loc?.file) return said("Svelte", "", at.__svelte_meta.loc.file);
      const vue = at.__vueParentComponent?.type ?? at.__vue__?.$options;
      if (vue?.__file) return said("Vue", vue.name ?? vue.__name, vue.__file);
      const key = Object.keys(at).find((k) => /^__react(Fiber|InternalInstance)\$/.test(k));
      if (!key) continue;
      let where = null;
      for (let fiber = at[key], n = 0; fiber && n < 60; fiber = fiber.return, n++) {
        if (!("_debugOwner" in fiber)) return "";
        where ??= fiber._debugSource ? [fiber._debugSource.fileName, fiber._debugSource.lineNumber] : traced(fiber) ? [traced(fiber)] : null;
        const type = fiber.type?.render ?? fiber.type?.type ?? fiber.type;
        const name = fiber.type?.displayName ?? type?.displayName ?? (typeof type === "function" ? type.name : null);
        if (name) return said("React", name, ...(where ?? []));
      }
      return "";
    }
    return "";
  } catch {
    return "";
  }
}
