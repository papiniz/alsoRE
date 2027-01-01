(() => {
  const box = document.getElementById("lang");
  const button = box.querySelector("button");
  const list = box.querySelector("ul");
  const options = [...list.querySelectorAll("[role=option]")];
  const nodes = [...document.querySelectorAll("[data-en]")].map((n) => ({ node: n, tr: n.textContent, en: n.dataset.en, de: n.dataset.de, ru: n.dataset.ru }));
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let current = "tr";
  let busy = false;

  const apply = (lang) => {
    current = lang;
    for (const item of nodes) item.node.textContent = item[lang];
    document.documentElement.lang = lang;
    for (const option of options) {
      const chosen = option.dataset.lang === lang;
      option.setAttribute("aria-selected", chosen);
      if (!chosen) continue;
      button.querySelector("span").textContent = option.querySelector("span").textContent;
      button.querySelector(".current").replaceChildren(option.querySelector(".flag").cloneNode(true));
    }
  };

  const onScreen = () =>
    nodes
      .map((item) => item.node)
      .filter((n) => {
        const r = n.getBoundingClientRect();
        return r.width && r.bottom > 0 && r.top < innerHeight && !n.closest(".reveal:not(.in), .pinned .step:not(.on)");
      });

  function sample(elements) {
    const page = document.createElement("canvas");
    page.width = innerWidth;
    page.height = innerHeight;
    const ctx = page.getContext("2d", { willReadFrequently: true });
    ctx.textBaseline = "middle";
    for (const element of elements) {
      const style = getComputedStyle(element);
      ctx.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
      ctx.fillStyle = element.dataset.ink;
      for (const text of element.childNodes) {
        if (text.nodeType !== Node.TEXT_NODE) continue;
        for (const word of text.textContent.matchAll(/\S+/g)) {
          const range = document.createRange();
          range.setStart(text, word.index);
          range.setEnd(text, word.index + word[0].length);
          const r = range.getClientRects()[0];
          if (r) ctx.fillText(word[0], r.left, r.top + r.height / 2, r.width + 1);
        }
      }
    }
    const data = ctx.getImageData(0, 0, page.width, page.height).data;
    const grains = [];
    for (let y = 0; y < page.height; y += 2) {
      for (let x = 0; x < page.width; x += 2) {
        const i = (y * page.width + x) * 4;
        if (data[i + 3] < 110) continue;
        grains.push({
          x,
          y,
          color: data[i] > 150 && data[i + 1] < 90 ? "#d8161d" : data[i + 1] > 180 ? "#fff" : data[i + 1] > 50 ? "#5b564d" : "#121110",
          dx: 20 + Math.random() * 90,
          dy: -60 + Math.random() * 90,
          delay: (x / page.width) * 0.35 + Math.random() * 0.15,
        });
      }
    }
    const most = 9000;
    return grains.length > most ? grains.filter((_, i) => i % Math.ceil(grains.length / most) === 0) : grains;
  }

  function fly(ctx, grains, duration, gathering) {
    return new Promise((done) => {
      let start = 0;
      const step = (now) => {
        start ||= now;
        const t = (now - start) / duration;
        ctx.clearRect(0, 0, innerWidth, innerHeight);
        let color = "";
        for (const g of grains) {
          const p = Math.max(0, Math.min(1, (t - g.delay) / 0.5));
          const away = gathering ? (1 - p) ** 3 : p ** 2;
          if (away >= 0.999) continue;
          if (color !== g.color) ctx.fillStyle = color = g.color;
          ctx.globalAlpha = 1 - away;
          ctx.fillRect(g.x + g.dx * away * (gathering ? -1 : 1), g.y + g.dy * away + Math.sin(g.x * 0.09 + away * 9) * 9 * away, 2.3, 2.3);
        }
        if (t < 1) requestAnimationFrame(step);
        else done();
      };
      requestAnimationFrame(step);
    });
  }

  async function change(lang) {
    if (busy || lang === current) return;
    localStorage.setItem("lang", lang);
    if (calm) return apply(lang);
    busy = true;
    const sky = document.createElement("canvas");
    sky.width = innerWidth;
    sky.height = innerHeight;
    sky.style.cssText = "position:fixed;inset:0;z-index:90;pointer-events:none";
    const ctx = sky.getContext("2d");
    const ink = (elements) => {
      for (const n of elements) {
        n.style.color = "";
        n.dataset.ink = getComputedStyle(n).color;
      }
    };
    const hide = (elements) => elements.forEach((n) => (n.style.color = "transparent"));

    const before = onScreen();
    ink(before);
    const leaving = sample(before);
    document.body.append(sky);
    hide(before);
    await fly(ctx, leaving, 520, false);
    before.forEach((n) => (n.style.color = ""));
    apply(lang);
    const after = onScreen();
    ink(after);
    const arriving = sample(after);
    hide(after);
    await fly(ctx, arriving, 620, true);
    after.forEach((n) => (n.style.color = ""));
    sky.remove();
    busy = false;
  }

  const open = (shown) => {
    box.classList.toggle("open", shown);
    button.setAttribute("aria-expanded", shown);
    if (shown) options.find((o) => o.dataset.lang === current).focus();
  };

  button.addEventListener("click", () => open(!box.classList.contains("open")));
  for (const option of options) {
    option.addEventListener("click", () => {
      open(false);
      button.focus();
      void change(option.dataset.lang);
    });
  }
  box.addEventListener("keydown", (e) => {
    const at = options.indexOf(document.activeElement);
    if (e.key === "Escape") {
      open(false);
      button.focus();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!box.classList.contains("open")) open(true);
      else options[(at + (e.key === "ArrowDown" ? 1 : options.length - 1)) % options.length].focus();
    } else if ((e.key === "Enter" || e.key === " ") && at >= 0) {
      e.preventDefault();
      options[at].click();
    }
  });
  document.addEventListener("pointerdown", (e) => {
    if (!box.contains(e.target)) open(false);
  });

  const known = options.map((o) => o.dataset.lang);
  const wanted = localStorage.getItem("lang") ?? navigator.language.slice(0, 2);
  apply(known.includes(wanted) ? wanted : "en");
})();
