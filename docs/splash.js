const PAPER = "#f2f0ea";
const INK = "#121110";
const RED = "#d8161d";
const BITE = 620;
const PRINT = 1150;
const SCATTER = 1620;
const REVEAL = 2100;
export const SPLASH_MS = 2550;

const GLYPHS = "0123456789ABCDEF{}[]()<>;:=+-*/&#$%";

const clamp = (v) => Math.max(0, Math.min(1, v));
const ease = (v) => 1 - (1 - v) ** 3;

function seeded(seed) {
  let state = (Math.abs(Math.round(seed)) % 2147483646) + 1;
  return () => (state = (state * 48271) % 2147483647) / 2147483647;
}

function layer(width, height) {
  const c = document.createElement("canvas");
  c.width = width;
  c.height = height;
  return c;
}

function pen(ctx, boil) {
  const trace = (points, amp, closed, seed) => {
    const next = seeded(seed * 977 + boil * 131 + 7);
    const path = closed ? [...points, points[0]] : points;
    ctx.beginPath();
    for (let i = 0; i < path.length - 1; i++) {
      const [x0, y0] = path[i];
      const [x1, y1] = path[i + 1];
      const pieces = Math.max(1, Math.round(Math.hypot(x1 - x0, y1 - y0) / 16));
      for (let k = 0; k <= pieces; k++) {
        const x = x0 + ((x1 - x0) * k) / pieces + (next() - 0.5) * amp;
        const y = y0 + ((y1 - y0) * k) / pieces + (next() - 0.5) * amp;
        if (i === 0 && k === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
    }
  };
  return {
    fill(color, points, seed, amp = 2.4) {
      trace(points, amp, true, seed);
      ctx.fillStyle = color;
      ctx.fill();
    },
    line(color, width, points, seed, amp = 2) {
      trace(points, amp, false, seed);
      ctx.strokeStyle = color;
      ctx.lineWidth = width;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.stroke();
    },
  };
}

function ring(cx, cy, rx, ry, count = 40, from = 0, to = Math.PI * 2) {
  return Array.from({ length: count + 1 }, (_, i) => {
    const a = from + ((to - from) * i) / count;
    return [cx + Math.cos(a) * rx, cy + Math.sin(a) * ry];
  });
}

function curve(a, b, c, count = 16) {
  return Array.from({ length: count + 1 }, (_, i) => {
    const k = i / count;
    return [0, 1].map((n) => (1 - k) ** 2 * a[n] + 2 * (1 - k) * k * b[n] + k * k * c[n]);
  });
}

export function scene(ctx, t, loop = false) {
  const draw = pen(ctx, Math.floor(t / 90));
  const bite = clamp((t - BITE) / 200);
  const pull = Math.sin(bite * Math.PI * 0.5) * (loop ? 1 - clamp((t - 1700) / 500) : 1);

  draw.fill(RED, ring(760, 430, 214, 214, 44).slice(0, -1), 1, 3.2);

  const [left, right] = loop ? [450, 1232] : [150, 1450];
  if (loop) {
    draw.line(INK, 2.2, [[452, 546], [480, 530]], 2, 2);
    draw.line(INK, 3.5, [[480, 530], [504, 516], [532, 530], [566, 548]], 6, 3);
    draw.line(INK, 3.5, [[966, 548], [1046, 502], [1108, 526], [1160, 496], [1208, 532]], 3, 3);
    draw.line(INK, 2.2, [[1208, 532], [1232, 546]], 7, 2);
    draw.line(INK, 2, [[448, 550], [478, 550]], 8, 2);
    draw.line(INK, 5, [[478, 550], [560, 549]], 4, 3);
    draw.line(INK, 5, [[962, 549], [1202, 550]], 5, 3);
    draw.line(INK, 2, [[1202, 550], [1236, 550]], 9, 2);
  } else {
    draw.line(INK, 3.5, [[190, 548], [292, 510], [356, 532], [452, 470], [528, 528], [566, 548]], 2, 3);
    draw.line(INK, 3.5, [[966, 548], [1046, 502], [1108, 526], [1182, 482], [1262, 540], [1330, 522], [1420, 548]], 3, 3);
    draw.line(INK, 5, [[150, 550], [560, 549]], 4, 3);
    draw.line(INK, 5, [[962, 549], [1450, 551]], 5, 3);
  }

  const water = seeded(12);
  for (let i = 0; i < 74; i++) {
    const y = 566 + water() ** 0.9 * 196;
    const x = 190 + water() * 1220;
    const w = 14 + water() * 70;
    const under = Math.abs(x + w / 2 - 760);
    if (under < 190 && y < 730) continue;
    if (loop && (x < left || x + w > right || y > 724)) continue;
    draw.line(INK, 2 + water() * 2.4, [[x, y], [x + w, y]], 20 + i, 1.6);
  }
  for (let i = 0; i < 9; i++) {
    const y = 566 + i * 11;
    const half = 196 - i * 17 + (i % 2) * 22;
    const slide = Math.sin(t / 260 + i * 1.7) * 7;
    if (y > 598 && y < 660) continue;
    draw.line(RED, 6 - i * 0.35, [[760 - half + slide, y], [760 - half * 0.2 + slide, y]], 120 + i, 1.5);
    draw.line(RED, 6 - i * 0.35, [[760 + half * 0.05 + slide, y], [760 + half * 0.86 + slide, y]], 140 + i, 1.5);
  }

  const bob = Math.sin(t / 340) * 2.5;
  const shift = (points) => points.map(([x, y]) => [x, y + bob]);

  draw.fill(INK, shift([[566, 606], [604, 622], [660, 628], [850, 626], [900, 614], [934, 594], [918, 640], [884, 664], [846, 670], [648, 671], [606, 660]]), 30);
  [[686, 678, 130], [670, 691, 178], [708, 705, 118], [688, 720, 70], [726, 736, 52]].forEach(([x, y, w], i) => {
    const slide = Math.sin(t / 230 + i * 2) * 8;
    draw.line(INK, 8 - i * 1.1, [[x + slide, y], [x + w + slide, y]], 160 + i, 1.8);
  });

  draw.fill(INK, shift([[682, 630], [668, 606], [672, 566], [686, 534], [708, 522], [730, 526], [742, 542], [738, 566], [734, 590], [766, 582], [792, 578], [810, 590], [822, 622], [842, 626], [842, 636], [806, 636], [790, 606], [756, 622], [724, 628]]), 31);
  draw.fill(INK, shift(ring(722, 500, 21, 23, 20).slice(0, -1)), 32, 1.8);
  draw.fill(INK, shift([[674, 488], [698, 482], [704, 460], [722, 452], [744, 460], [750, 480], [786, 487], [730, 495]]), 33, 1.8);
  draw.fill(INK, shift([[708, 556], [748, 576], [744, 600], [716, 604]]), 36, 1.2);
  draw.line(INK, 16, shift([[718, 548], [744, 582], [786, 560]]), 34, 1.4);
  draw.line(PAPER, 2.5, shift([[716, 552], [739, 580]]), 35, 1);

  const grip = [780, 564 + bob];
  const tip = [1068, 440 + bob + pull * 64];
  draw.line(INK, 5, curve(grip, [908, 398 + bob - pull * 12], tip), 40, 1);
  const float = [1118, 652 + pull * 16 + Math.sin(t / 130) * 2.5 * (1 - bite)];
  draw.line(INK, 1.8, curve(tip, [(tip[0] + float[0]) / 2 + 20 * (1 - bite), (tip[1] + float[1]) / 2 + 18 * (1 - bite)], float), 41, 0.8);
  draw.fill(RED, ring(float[0], float[1] + 4, 9, 11, 14).slice(0, -1), 42, 1.4);

  const rings = bite > 0 ? 3 : 1;
  for (let i = 0; i < rings; i++) {
    const life = bite > 0 ? clamp((t - BITE - i * 110) / 520) : 0.25;
    if (life <= 0 || life >= 1) continue;
    draw.line(INK, 3.4 * (1 - life) + 0.8, ring(float[0], float[1] + 12, 18 + life * 86, 4 + life * 14, 30, 0.25, Math.PI * 2 - 0.25), 50 + i, 1.2);
  }

  const leap = clamp((t - BITE - 70) / 430);
  if (leap > 0 && !(loop && leap >= 1)) {
    ctx.save();
    ctx.translate(1134 + leap * 104, 650 - Math.sin(leap * Math.PI * 0.9) * 170);
    ctx.rotate(-1.05 + leap * 1.9);
    const fish = pen(ctx, Math.floor(t / 90));
    fish.fill(INK, [[38, 0], [24, -12], [2, -15], [-18, -8], [-32, -3], [-50, -18], [-44, 0], [-50, 18], [-32, 3], [-18, 8], [2, 13], [24, 10]], 60, 1.8);
    fish.fill(PAPER, ring(22, -3, 3.4, 3.4, 10).slice(0, -1), 61, 0.8);
    ctx.restore();
    const drop = seeded(44);
    for (let i = 0; i < 9; i++) {
      const x = 1120 + (drop() - 0.5) * 130 * leap * 2;
      const y = 650 - drop() * 70 * Math.sin(leap * Math.PI);
      draw.line(INK, 3.5, [[x, y], [x + 1, y - 7]], 70 + i, 0.8);
    }
  }

  ctx.fillStyle = INK;
  ctx.font = '700 66px Bahnschrift, "Segoe UI", sans-serif';
  ctx.textAlign = "center";
  ctx.textBaseline = "alphabetic";
  ctx.fillText("alsoRE", 800, 838);
}

function grain(width, height) {
  const tile = layer(220, 220);
  const ctx = tile.getContext("2d");
  const next = seeded(5);
  for (let i = 0; i < 2600; i++) {
    ctx.fillStyle = next() > 0.5 ? "rgba(70,60,45,0.09)" : "rgba(255,255,255,0.5)";
    ctx.fillRect(next() * 220, next() * 220, 1.2, 1.2);
  }
  const sheet = layer(width, height);
  const paper = sheet.getContext("2d");
  paper.fillStyle = PAPER;
  paper.fillRect(0, 0, width, height);
  paper.fillStyle = paper.createPattern(tile, "repeat");
  paper.fillRect(0, 0, width, height);
  return sheet;
}

function typed(art, sheet) {
  const { width, height } = art;
  const cell = Math.max(10, Math.round(width / 118));
  const cols = Math.ceil(width / cell);
  const rows = Math.ceil(height / cell);
  const small = layer(cols, rows);
  const c = small.getContext("2d", { willReadFrequently: true });
  c.drawImage(art, 0, 0, cols, rows);
  const data = c.getImageData(0, 0, cols, rows).data;

  const sprites = new Map();
  const sprite = (char, color) => {
    const key = color + char;
    if (!sprites.has(key)) {
      const s = layer(cell * 2, cell * 2);
      const g = s.getContext("2d");
      g.font = `700 ${cell * 1.28}px "Courier New", Consolas, monospace`;
      g.textAlign = "center";
      g.textBaseline = "middle";
      g.fillStyle = color;
      g.fillText(char, cell, cell);
      sprites.set(key, s);
    }
    return sprites.get(key);
  };

  const page = layer(width, height);
  const out = page.getContext("2d");
  out.drawImage(sheet, 0, 0);
  const glyphs = [];
  for (let y = 0; y < rows; y++) {
    for (let x = 0; x < cols; x++) {
      const i = (y * cols + x) * 4;
      const cover = data[i + 3] / 255;
      if (cover < 0.16) continue;
      const red = data[i] > 120 && data[i + 1] < 90;
      const image = sprite(GLYPHS[(Math.random() * GLYPHS.length) | 0], red ? RED : INK);
      const px = x * cell + cell / 2;
      const py = y * cell + cell / 2;
      out.globalAlpha = Math.min(1, 0.35 + cover);
      out.drawImage(image, px - cell, py - cell);
      glyphs.push({ x: px, y: py, image, turn: (Math.random() - 0.5) * 3, speed: 0.4 + Math.random() * 1.4 });
    }
  }
  return { page, glyphs, cell };
}

export function playSplash(canvas, done) {
  const ratio = Math.min(1, 1600 / window.innerWidth);
  const width = Math.round(window.innerWidth * ratio);
  const height = Math.round(window.innerHeight * ratio);
  const ctx = canvas.getContext("2d");
  canvas.width = width;
  canvas.height = height;
  canvas.style.background = PAPER;

  const s = Math.min(Math.max(width / 1600, height / 900), width / 760);
  const tx = width / 2 - 820 * s;
  const ty = height / 2 - 600 * s;
  const sheet = grain(width, height);
  const art = layer(width, height);
  const drawing = art.getContext("2d");
  let drawn = -1;
  const paint = (t) => {
    const step = Math.floor(t / 45);
    if (step === drawn) return;
    drawn = step;
    drawing.setTransform(1, 0, 0, 1, 0, 0);
    drawing.clearRect(0, 0, width, height);
    drawing.setTransform(s, 0, 0, s, tx, ty);
    scene(drawing, t);
  };
  paint(PRINT);
  const code = typed(art, sheet);
  drawn = -1;

  let frame = 0;
  let start = 0;
  let over = false;
  const finish = () => {
    if (over) return;
    over = true;
    done();
  };

  const draw = (now) => {
    start ||= now;
    const t = now - start;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;

    if (t < PRINT) {
      paint(t);
      ctx.drawImage(sheet, 0, 0);
      ctx.drawImage(art, 0, 0);
    } else if (t < SCATTER) {
      paint(PRINT);
      const row = code.cell;
      const line = Math.min(height, Math.ceil((clamp((t - PRINT) / (SCATTER - PRINT - 90)) * height) / row) * row);
      ctx.drawImage(sheet, 0, 0);
      ctx.drawImage(art, 0, 0);
      if (line > 0) ctx.drawImage(code.page, 0, 0, width, line, 0, 0, width, line);
      if (line < height) {
        ctx.fillStyle = RED;
        ctx.fillRect(0, line, width, 3);
      }
    } else if (t < REVEAL) {
      const p = clamp((t - SCATTER) / (REVEAL - SCATTER));
      ctx.drawImage(sheet, 0, 0);
      const cx = width / 2;
      const cy = height / 2;
      const push = p * p * p * 3.4;
      for (const g of code.glyphs) {
        const x = g.x + (g.x - cx) * push * g.speed;
        const y = g.y + (g.y - cy) * push * g.speed + p * p * g.turn * 40;
        if (x < -30 || y < -30 || x > width + 30 || y > height + 30) continue;
        const size = code.cell * 2 * (1 + p * p * g.speed * 1.6);
        ctx.drawImage(g.image, x - size / 2, y - size / 2, size, size);
      }
      ctx.globalAlpha = ease(clamp((p - 0.45) / 0.55));
      ctx.fillStyle = "#fff";
      ctx.fillRect(0, 0, width, height);
    } else {
      canvas.style.background = "transparent";
      canvas.style.pointerEvents = "none";
      ctx.clearRect(0, 0, width, height);
      ctx.globalAlpha = 1 - ease(clamp((t - REVEAL) / (SPLASH_MS - REVEAL)));
      ctx.fillStyle = "#fff";
      ctx.fillRect(0, 0, width, height);
    }

    if (t < SPLASH_MS) frame = requestAnimationFrame(draw);
    else finish();
  };

  frame = requestAnimationFrame(draw);
  const fallback = setTimeout(finish, SPLASH_MS + 1500);
  return () => {
    cancelAnimationFrame(frame);
    clearTimeout(fallback);
  };
}
