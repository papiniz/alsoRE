import { useEffect, useRef } from "react";

const HUSH = 190;

interface Star {
  x: number;
  y: number;
  size: number;
  glow: number;
  phase: number;
  speed: number;
  drift: number;
  red: boolean;
}

function stars(count: number): Star[] {
  let seed = 7;
  const next = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  return Array.from({ length: count }, (_, i) => {
    const depth = next() ** 2.4;
    return {
      x: next(),
      y: next(),
      size: 0.35 + depth * 1.35,
      glow: 0.2 + depth * 0.65,
      phase: next() * Math.PI * 2,
      speed: 0.25 + next() * 0.9,
      drift: 0.6 + depth * 3.2,
      red: i % 23 === 5,
    };
  });
}

export default function Backdrop() {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const sky = stars(420);
    const clouds = document.createElement("canvas");
    let width = 0;
    let height = 0;
    let ink = "#fff";
    let red = "#e5090f";
    let pointer: { x: number; y: number } | null = null;
    const hush = { x: 0, y: 0, strength: 0 };
    let frame = 0;
    let last = 0;

    const cloud = (c: CanvasRenderingContext2D, x: number, y: number, r: number, color: string, alpha: number) => {
      const gradient = c.createRadialGradient(x, y, 0, x, y, r);
      gradient.addColorStop(0, color);
      gradient.addColorStop(1, "transparent");
      c.globalAlpha = alpha;
      c.fillStyle = gradient;
      c.fillRect(x - r, y - r, r * 2, r * 2);
    };

    const prepare = () => {
      const style = getComputedStyle(document.documentElement);
      ink = style.getPropertyValue("--text").trim() || ink;
      red = style.getPropertyValue("--red").trim() || red;
      const light = document.documentElement.dataset.theme === "light";
      clouds.width = canvas.width;
      clouds.height = canvas.height;
      const c = clouds.getContext("2d")!;
      const w = clouds.width;
      const h = clouds.height;
      cloud(c, w * 0.92, h * 0.9, w * 0.55, red, light ? 0.07 : 0.17);
      cloud(c, w * 0.72, h * 0.62, w * 0.32, "#6d2bd9", light ? 0.04 : 0.09);
      cloud(c, w * 0.1, h * 0.05, w * 0.42, "#2b4fd9", light ? 0.04 : 0.08);
    };

    const paint = (now: number) => {
      const scale = devicePixelRatio || 1;
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.globalCompositeOperation = "source-over";
      ctx.globalAlpha = 1;
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.drawImage(clouds, 0, 0);
      ctx.setTransform(scale, 0, 0, scale, 0, 0);
      const seconds = calm ? 0 : now / 1000;
      for (const s of sky) {
        const x = (s.x * width + seconds * s.drift) % width;
        const y = s.y * height;
        const twinkle = calm ? 1 : 0.72 + 0.28 * Math.sin(s.phase + seconds * s.speed);
        ctx.globalAlpha = s.glow * twinkle;
        ctx.fillStyle = s.red ? red : ink;
        ctx.beginPath();
        ctx.arc(x, y, s.size, 0, Math.PI * 2);
        ctx.fill();
        if (s.size > 1.35) {
          ctx.globalAlpha = s.glow * twinkle * 0.14;
          ctx.beginPath();
          ctx.arc(x, y, s.size * 3.6, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      if (pointer) {
        hush.x += (pointer.x - hush.x) * 0.3;
        hush.y += (pointer.y - hush.y) * 0.3;
      }
      hush.strength += ((pointer ? 1 : 0) - hush.strength) * 0.12;
      if (hush.strength > 0.01) {
        ctx.globalCompositeOperation = "destination-out";
        ctx.globalAlpha = hush.strength;
        const gradient = ctx.createRadialGradient(hush.x, hush.y, 0, hush.x, hush.y, HUSH);
        gradient.addColorStop(0, "rgba(0,0,0,0.96)");
        gradient.addColorStop(0.5, "rgba(0,0,0,0.8)");
        gradient.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = gradient;
        ctx.fillRect(hush.x - HUSH, hush.y - HUSH, HUSH * 2, HUSH * 2);
      }
    };

    const loop = (now: number) => {
      frame = requestAnimationFrame(loop);
      if (now - last < 33 || !width) return;
      last = now;
      paint(now);
    };

    const resize = () => {
      const box = canvas.getBoundingClientRect();
      width = box.width;
      height = box.height;
      canvas.width = Math.round(width * devicePixelRatio);
      canvas.height = Math.round(height * devicePixelRatio);
      prepare();
      paint(performance.now());
    };

    const move = (e: PointerEvent) => {
      const box = canvas.getBoundingClientRect();
      const x = e.clientX - box.left;
      const y = e.clientY - box.top;
      if (!pointer && hush.strength < 0.05) Object.assign(hush, { x, y });
      pointer = { x, y };
    };
    const leave = () => (pointer = null);

    const sizes = new ResizeObserver(resize);
    sizes.observe(canvas);
    const theme = new MutationObserver(resize);
    theme.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    addEventListener("pointermove", move, { passive: true });
    document.documentElement.addEventListener("pointerleave", leave);
    frame = requestAnimationFrame(loop);
    return () => {
      cancelAnimationFrame(frame);
      sizes.disconnect();
      theme.disconnect();
      removeEventListener("pointermove", move);
      document.documentElement.removeEventListener("pointerleave", leave);
    };
  }, []);

  return <canvas ref={ref} className="backdrop" aria-hidden />;
}
