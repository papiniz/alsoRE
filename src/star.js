const STYLE = `
html.star, html.star * { cursor: none !important; }
html.star textarea, html.star [contenteditable="true"], html.star input:not([type="checkbox"]):not([type="radio"]):not([type="range"]) { cursor: text !important; }
#star { position: fixed; inset: auto; left: 0; top: 0; margin: 0; padding: 0; border: 0; width: 0; height: 0; overflow: visible; background: none; pointer-events: none; }
#star .head { position: absolute; left: 0; top: 0; width: 0; height: 0; opacity: 0; transition: opacity 0.15s; }
#star.on .head { opacity: 1; }
#star .head svg { position: absolute; left: -11px; top: -11px; width: 22px; height: 22px; overflow: visible; transition: scale 0.2s, rotate 0.35s;
  filter: drop-shadow(0 0 2px #fff) drop-shadow(0 0 5px #ff5a61) drop-shadow(0 0 10px #ff1f2a); }
#star .head path { transform-origin: 17px 17px; animation: star-twinkle 1.7s ease-in-out infinite; }
#star.over .head svg { scale: 1.35; rotate: 45deg; }
#star.down .head svg { scale: 0.7; }
@keyframes star-twinkle { 50% { transform: scale(0.82); } }
@media (prefers-reduced-motion: reduce) { #star .head path { animation: none; } }
`;

const SHAPE = `<svg viewBox="0 0 34 34" aria-hidden="true"><path fill="#fff" d="M17 0C18 11 23 16 34 17C23 18 18 23 17 34C16 23 11 18 0 17C11 16 16 11 17 0Z"/><path fill="#fff" opacity="0.75" d="M8 8C13 13 15 15 17 15C19 15 21 13 26 8C21 13 19 15 19 17C19 19 21 21 26 26C21 21 19 19 17 19C15 19 13 21 8 26C13 21 15 19 15 17C15 15 13 13 8 8Z"/></svg>`;

const CLICKABLE = 'a, button, summary, select, label, [role="button"], [role="tab"], input[type="checkbox"], input[type="radio"]';
const TYPING = 'textarea, [contenteditable="true"], input:not([type="checkbox"]):not([type="radio"]):not([type="range"])';

export function startStar() {
  if (!matchMedia("(pointer: fine)").matches || !HTMLElement.prototype.showPopover) return () => {};
  const style = document.createElement("style");
  style.textContent = STYLE;
  const root = document.createElement("div");
  root.id = "star";
  root.popover = "manual";
  root.setAttribute("aria-hidden", "true");
  root.innerHTML = `<div class="head">${SHAPE}</div>`;
  const head = root.firstElementChild;
  document.head.append(style);
  document.body.append(root);
  root.showPopover();
  document.documentElement.classList.add("star");

  let dialog = null;
  const move = (e) => {
    const open = document.querySelector("dialog[open]");
    if (open !== dialog) {
      dialog = open;
      root.hidePopover();
      root.showPopover();
    }
    head.style.transform = `translate3d(${e.clientX}px, ${e.clientY}px, 0)`;
    const target = e.target instanceof Element ? e.target : null;
    const shown = e.pointerType === "mouse" && !target?.closest(TYPING);
    root.classList.toggle("on", shown);
    root.classList.toggle("over", !!target?.closest(CLICKABLE));
  };
  const down = () => root.classList.add("down");
  const up = () => root.classList.remove("down");
  const leave = () => root.classList.remove("on");

  addEventListener("pointermove", move, { passive: true });
  addEventListener("pointerdown", down);
  addEventListener("pointerup", up);
  document.documentElement.addEventListener("pointerleave", leave);
  return () => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerdown", down);
    removeEventListener("pointerup", up);
    document.documentElement.removeEventListener("pointerleave", leave);
    document.documentElement.classList.remove("star");
    style.remove();
    root.remove();
  };
}
