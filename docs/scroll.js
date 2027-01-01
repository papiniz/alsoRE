(() => {
  const root = document.documentElement;
  const tour = document.querySelector(".tour");
  const steps = [...tour.querySelectorAll(".step")];
  const chapters = [...tour.querySelectorAll(".chapters button")];
  const motion = root.classList.contains("motion");
  const roomy = matchMedia("(min-width: 600px) and (min-height: 520px)");
  const dots = document.getElementById("dots");
  const zoom = document.getElementById("zoom");
  const lang = document.getElementById("lang");
  const clamp = (v, min, max) => Math.max(min, Math.min(max, v));
  const place = (element) => element.getBoundingClientRect().top + scrollY;
  const reach = () => tour.offsetHeight - innerHeight;
  const deepest = () => root.scrollHeight - innerHeight;
  const stepAt = (i) => place(tour) + ((i + 0.5) / steps.length) * reach();

  let stepped = false;
  let frame = 0;
  let moved = 0;
  let wheeled = 0;

  steps.forEach((step) => step.querySelectorAll(".log span").forEach((line, i) => (line.style.transitionDelay = `${250 + i * 110}ms`)));

  const stops = () => {
    const centred = (element) => place(element) - Math.max(0, (innerHeight - element.offsetHeight) / 2);
    const list = [
      0,
      centred(document.querySelector(".hero > .shot")),
      centred(document.getElementById("araclar")),
      ...steps.map((_, i) => stepAt(i)),
      place(document.getElementById("indir")),
      deepest(),
    ];
    return list
      .map((y) => Math.round(clamp(y, 0, deepest())))
      .sort((a, b) => a - b)
      .filter((y, i, all) => i === all.length - 1 || all[i + 1] - y > 140);
  };

  const glide = (target) => {
    cancelAnimationFrame(frame);
    const from = scrollY;
    const distance = clamp(target, 0, deepest()) - from;
    if (!motion) return scrollTo(0, from + distance);
    const length = clamp(420 + Math.abs(distance) * 0.35, 520, 900);
    let start = 0;
    const run = (now) => {
      start ||= now;
      const p = Math.min(1, (now - start) / length);
      scrollTo(0, from + distance * (p < 0.5 ? 4 * p ** 3 : 1 - (-2 * p + 2) ** 3 / 2));
      frame = p < 1 ? requestAnimationFrame(run) : 0;
    };
    frame = requestAnimationFrame(run);
  };

  const move = (direction) => {
    const list = stops();
    const target = direction > 0 ? list.find((y) => y > scrollY + 12) : list.findLast((y) => y < scrollY - 12);
    if (target === undefined) return;
    moved = performance.now();
    glide(target);
  };

  const indicate = () => {
    if (!stepped) return;
    const list = stops();
    if (dots.childElementCount !== list.length) {
      dots.replaceChildren(
        ...list.map((_, i) => {
          const dot = document.createElement("button");
          dot.type = "button";
          dot.setAttribute("aria-label", `${i + 1} / ${list.length}`);
          dot.addEventListener("click", () => glide(stops()[i]));
          return dot;
        }),
      );
    }
    const near = list.reduce((best, y, i) => (Math.abs(y - scrollY) < Math.abs(list[best] - scrollY) ? i : best), 0);
    [...dots.children].forEach((dot, i) => dot.setAttribute("aria-current", i === near));
  };

  const update = () => {
    indicate();
    if (!stepped) return;
    const progress = clamp((scrollY - place(tour)) / reach(), 0, 1);
    const at = Math.min(steps.length - 1, Math.floor(progress * steps.length));
    steps.forEach((step, i) => {
      step.classList.toggle("on", i === at);
      step.classList.toggle("past", i < at);
      step.classList.toggle("deep", i < at - 2);
    });
    chapters.forEach((button, i) => button.setAttribute("aria-current", i === at));
  };

  const layout = () => {
    stepped = motion && roomy.matches;
    root.classList.toggle("stepped", stepped);
    tour.classList.toggle("pinned", stepped);
    tour.style.height = stepped ? `${100 + steps.length * 70}vh` : "";
    if (!stepped) steps.forEach((step) => step.classList.remove("on", "past", "deep"));
    update();
  };

  chapters.forEach((button, i) => button.addEventListener("click", () => glide(stepAt(i))));

  document.querySelectorAll('a[href^="#"]').forEach((link) =>
    link.addEventListener("click", (e) => {
      e.preventDefault();
      const name = link.getAttribute("href").slice(1);
      const target = name === "agentlar" ? (stepped ? stepAt(5) : place(steps[5])) : name === "analiz" && stepped ? stepAt(0) : place(document.getElementById(name));
      glide(target);
    }),
  );

  addEventListener("wheel", (e) => {
    if (!stepped || e.ctrlKey || zoom.open || Math.abs(e.deltaY) < Math.abs(e.deltaX)) return;
    e.preventDefault();
    const now = performance.now();
    const pause = now - wheeled > 160;
    wheeled = now;
    if (Math.abs(e.deltaY) < 4 || now - moved < 450 || (!pause && now - moved < 1000)) return;
    move(Math.sign(e.deltaY));
  }, { passive: false });

  addEventListener("keydown", (e) => {
    if (!stepped || zoom.open || lang.contains(e.target) || e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key === " " && e.target.closest("button, a")) return;
    const direction = ["ArrowDown", "PageDown", " "].includes(e.key) ? 1 : ["ArrowUp", "PageUp"].includes(e.key) ? -1 : 0;
    if (!direction) return;
    e.preventDefault();
    move(e.shiftKey && e.key === " " ? -1 : direction);
  });

  let queued = false;
  addEventListener("scroll", () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => {
      queued = false;
      update();
    });
  }, { passive: true });
  addEventListener("resize", layout);
  addEventListener("load", layout);
  layout();

  document.addEventListener("click", (e) => {
    if (zoom.open) return zoom.close();
    const image = e.target.closest?.("img.shot");
    if (!image) return;
    zoom.firstElementChild.src = image.src;
    zoom.showModal();
  });
})();
