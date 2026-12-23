for (const k of ["RTCPeerConnection", "webkitRTCPeerConnection"]) delete globalThis[k];
if (parent !== self && parent === top) {
  addEventListener("wheel", (e) => {
    if (!e.isTrusted || e.defaultPrevented || e.ctrlKey || !e.deltaY) return;
    for (let box = e.target; box instanceof Element; box = box.parentElement) {
      const root = box === document.scrollingElement, how = getComputedStyle(box).overflowY;
      const rolls = root ? how !== "hidden" : how === "auto" || how === "scroll";
      const left = e.deltaY < 0 ? box.scrollTop : box.scrollHeight - box.clientHeight - box.scrollTop;
      if (rolls && left > 1) return;
    }
    parent.postMessage({ novaWheel: e.deltaY * (e.deltaMode ? 20 : 1) }, "*");
  }, { passive: true });
}
