import { useEffect, useRef, useState } from "react";
import brand from "../brand.json";

interface Byte {
  text: string;
  red: boolean;
  fromX: number;
  fromY: number;
  x: number;
  y: number;
  delay: number;
  vx: number;
  vy: number;
  spin: number;
}

const GATHER = 1150;
const HOLD = 380;
const BLAST = 750;
export const SPLASH_MS = GATHER + HOLD + BLAST;

const hex = () => Math.floor(Math.random() * 256).toString(16).padStart(2, "0").toUpperCase();
const easeOut = (t: number) => 1 - (1 - t) ** 3;

function targets(width: number, height: number): [number, number][] {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  const size = Math.min(width / 4.2, 240);
  ctx.font = `700 ${size}px Bahnschrift, "Segoe UI", sans-serif`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillStyle = "#fff";
  ctx.fillText(brand.name, width / 2, height / 2);
  const data = ctx.getImageData(0, 0, width, height).data;
  const step = Math.max(9, Math.round(size / 17));
  const points: [number, number][] = [];
  for (let y = step / 2; y < height; y += step)
    for (let x = step / 2; x < width; x += step * 1.25)
      if (data[(Math.floor(y) * width + Math.floor(x)) * 4 + 3] > 128) points.push([x, y]);
  return points;
}

export default function Splash() {
  const [done, setDone] = useState(() => matchMedia("(prefers-reduced-motion: reduce)").matches);
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas || done) return;
    const ctx = canvas.getContext("2d")!;
    const width = window.innerWidth;
    const height = window.innerHeight;
    const scale = window.devicePixelRatio || 1;
    canvas.width = width * scale;
    canvas.height = height * scale;
    ctx.scale(scale, scale);

    const points = targets(width, height);
    const bytes: Byte[] = points.map(([x, y], i) => {
      const angle = Math.atan2(y - height / 2, x - width / 2) + (Math.random() - 0.5) * 0.9;
      const speed = 500 + Math.random() * 1100;
      return {
        text: hex(),
        red: i % 7 === 3,
        fromX: Math.random() * width,
        fromY: Math.random() < 0.5 ? -40 - Math.random() * height * 0.4 : height + 40 + Math.random() * height * 0.4,
        x,
        y,
        delay: (x / width) * 420 + Math.random() * 130,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * speed,
        spin: (Math.random() - 0.5) * 9,
      };
    });

    const fontSize = Math.max(8, Math.round(Math.min(width / 4.2, 240) / 20));
    let start = 0;
    let frame = 0;
    const draw = (now: number) => {
      start ||= now;
      const time = now - start;
      const blast = time - GATHER - HOLD;
      ctx.clearRect(0, 0, width, height);
      ctx.fillStyle = "#000";
      ctx.globalAlpha = blast > 0 ? Math.max(0, 1 - blast / (BLAST * 0.8)) : 1;
      ctx.fillRect(0, 0, width, height);
      ctx.font = `${fontSize}px "Cascadia Mono", Consolas, monospace`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      for (const b of bytes) {
        if (blast <= 0) {
          const t = Math.min(1, Math.max(0, (time - b.delay) / (GATHER - 550)));
          if (t < 1 && Math.random() < 0.2) b.text = hex();
          const e = easeOut(t);
          ctx.globalAlpha = Math.min(1, t * 2);
          ctx.fillStyle = b.red ? "#e5090f" : "#fff";
          ctx.fillText(b.text, b.fromX + (b.x - b.fromX) * e, b.fromY + (b.y - b.fromY) * e);
        } else {
          const s = blast / 1000;
          const p = blast / BLAST;
          ctx.save();
          ctx.translate(b.x + b.vx * s, b.y + b.vy * s + 500 * s * s);
          ctx.rotate(b.spin * s);
          ctx.globalAlpha = Math.max(0, 1 - p);
          ctx.fillStyle = b.red || p < 0.18 ? "#e5090f" : "#fff";
          ctx.scale(1 + p * 1.6, 1 + p * 1.6);
          ctx.fillText(b.text, 0, 0);
          ctx.restore();
        }
      }
      if (blast > 0 && blast < 140) {
        ctx.globalAlpha = 0.35 * (1 - blast / 140);
        ctx.fillStyle = "#e5090f";
        ctx.fillRect(0, 0, width, height);
      }
      if (blast >= BLAST) setDone(true);
      else frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    const fallback = setTimeout(() => setDone(true), GATHER + HOLD + BLAST + 1500);
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(fallback);
    };
  }, [done]);

  if (done) return null;
  return <canvas ref={ref} className="splash" aria-hidden onClick={() => setDone(true)} />;
}
