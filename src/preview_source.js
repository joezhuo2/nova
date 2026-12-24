(steps) => {
  let [scope, el] = [document, null];
  for (const css of steps) {
    el = scope?.querySelector(css);
    if (!el) return null;
    scope = el.shadowRoot ?? (/^i?frame$/.test(el.localName) ? el.contentDocument : null);
  }
  const said = (kind, name, file, line) => ({ kind, name: String(name ?? "").slice(0, 100), file: String(file ?? "").slice(0, 300), line: Number.isInteger(line) ? line : null });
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
      if (!("_debugOwner" in fiber)) return null;
      where ??= fiber._debugSource ? [fiber._debugSource.fileName, fiber._debugSource.lineNumber] : traced(fiber) ? [traced(fiber)] : null;
      const type = fiber.type?.render ?? fiber.type?.type ?? fiber.type;
      const name = fiber.type?.displayName ?? type?.displayName ?? (typeof type === "function" ? type.name : null);
      if (name) return said("React", name, ...(where ?? []));
    }
    return null;
  }
  return null;
}
