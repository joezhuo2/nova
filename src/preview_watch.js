addEventListener("focusin", (e) => {
  if (!e.isTrusted || !navigator.userActivation.isActive) return;
  let box = e.composedPath()[0];
  if (!box.matches?.("input,textarea") && !box.isContentEditable) return;
  while (box.parentElement?.isContentEditable) box = box.parentElement;
  let page = globalThis;
  try {
    page = top.document && top;
  } catch {}
  (page.nova ??= { next: 0, refs: new Map(), ids: new WeakMap() }).box = new WeakRef(box);
}, true);
