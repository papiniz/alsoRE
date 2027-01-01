const HORIZON = 592;
const WATERLINE = 662;
const MOON = { x: 735, y: 452, r: 158 };
const BITE = 640;
const CODE = 1150;
const BLAST = 1600;
const WHITE = 1880;
const REVEAL = 2080;
export const SPLASH_MS = 2600;

const GLYPHS = "0123456789ABCDEF<>{}[]();=+*&^%$#";

const clamp = (v) => Math.max(0, Math.min(1, v));
const ease = (v) => 1 - (1 - v) ** 3;

function seeded(seed) {
  return () => (seed = (seed * 48271) % 2147483647) / 2147483647;
}

function layer(width, height) {
  const c = document.createElement("canvas");
  c.width = width;
  c.height = height;
  return c;
}

function linear(ctx, y0, y1, stops) {
  const g = ctx.createLinearGradient(0, y0, 0, y1);
  for (const [at, color] of stops) g.addColorStop(at, color);
  return g;
}

function radial(ctx, x, y, r0, r1, stops) {
  const g = ctx.createRadialGradient(x, y, r0, x, y, r1);
  for (const [at, color] of stops) g.addColorStop(at, color);
  return g;
}

function ellipse(ctx, x, y, rx, ry, fill) {
  ctx.fillStyle = fill;
  ctx.beginPath();
  ctx.ellipse(x, y, rx, ry, 0, 0, Math.PI * 2);
  ctx.fill();
}

function ridge(ctx, base, height, seed, color) {
  const next = seeded(seed);
  const waves = [
    [next() * 6, 0.0045, 0.55],
    [next() * 6, 0.012, 0.3],
    [next() * 6, 0.031, 0.15],
  ];
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.moveTo(-900, HORIZON + 2);
  for (let x = -900; x <= 2500; x += 12) {
    const h = waves.reduce((sum, [phase, f, a]) => sum + Math.sin(x * f + phase) * a, 0);
    const dip = 1 - 0.75 * Math.exp(-(((x - MOON.x) / 260) ** 2));
    ctx.lineTo(x, base - (h * 0.5 + 0.5) * height * dip);
  }
  ctx.lineTo(2500, HORIZON + 2);
  ctx.fill();
}

function pines(ctx, seed, color) {
  const next = seeded(seed);
  ctx.fillStyle = color;
  for (let x = -900; x < 2500; x += 6 + next() * 9) {
    const near = Math.abs(x - MOON.x);
    const h = (10 + next() * 34) * (near < 240 ? 0.25 + (near / 240) * 0.75 : 1);
    const y = HORIZON + 2;
    ctx.beginPath();
    ctx.moveTo(x - h * 0.23, y);
    ctx.lineTo(x, y - h);
    ctx.lineTo(x + h * 0.23, y);
    ctx.fill();
  }
}

function backdrop(ctx) {
  ctx.fillStyle = linear(ctx, -200, HORIZON, [
    [0, "#010104"],
    [0.55, "#0a0512"],
    [0.82, "#230815"],
    [1, "#561020"],
  ]);
  ctx.fillRect(-900, -900, 3400, HORIZON + 900);

  ctx.fillStyle = radial(ctx, MOON.x, MOON.y, MOON.r * 0.8, MOON.r * 3.6, [
    [0, "rgba(255,52,62,0.55)"],
    [0.35, "rgba(229,9,15,0.18)"],
    [1, "rgba(229,9,15,0)"],
  ]);
  ctx.fillRect(-900, -900, 3400, HORIZON + 900);

  ctx.save();
  ctx.beginPath();
  ctx.arc(MOON.x, MOON.y, MOON.r, 0, Math.PI * 2);
  ctx.clip();
  ctx.fillStyle = radial(ctx, MOON.x - 45, MOON.y - 55, 10, MOON.r * 1.35, [
    [0, "#fff3ee"],
    [0.28, "#ffb3a6"],
    [0.65, "#ff4a4f"],
    [1, "#b00512"],
  ]);
  ctx.fillRect(MOON.x - MOON.r, MOON.y - MOON.r, MOON.r * 2, MOON.r * 2);
  const next = seeded(11);
  for (let i = 0; i < 34; i++) {
    const x = MOON.x + (next() - 0.5) * MOON.r * 1.8;
    const y = MOON.y + (next() - 0.5) * MOON.r * 1.8;
    const r = 5 + next() ** 3 * 38;
    ctx.fillStyle = radial(ctx, x, y, 0, r, [[0, "rgba(120,0,16,0.2)"], [0.7, "rgba(120,0,16,0.1)"], [1, "rgba(120,0,16,0)"]]);
    ctx.fillRect(x - r, y - r, r * 2, r * 2);
  }
  ctx.restore();

  ridge(ctx, HORIZON, 178, 5, "rgba(64,11,28,0.88)");
  ridge(ctx, HORIZON, 112, 23, "#240713");
  ridge(ctx, HORIZON, 46, 71, "#10040a");
  pines(ctx, 91, "#0b0307");

  ctx.fillStyle = linear(ctx, HORIZON, 1100, [[0, "#230911"], [0.2, "#0d040a"], [1, "#000"]]);
  ctx.fillRect(-900, HORIZON, 3400, 1500);
}

function sky(ctx, t, stars) {
  for (const star of stars) {
    ctx.globalAlpha = 0.25 + 0.6 * Math.abs(Math.sin(star.phase + t / 380));
    ctx.fillStyle = "#ffecec";
    ctx.fillRect(star.x - star.size, star.y - star.size, star.size * 2, star.size * 2);
    if (star.size > 1.7) {
      ctx.fillRect(star.x - star.size * 5, star.y - 0.4, star.size * 10, 0.8);
      ctx.fillRect(star.x - 0.4, star.y - star.size * 5, 0.8, star.size * 10);
    }
  }
  ctx.globalAlpha = 1;
  const shot = clamp((t - 260) / 520);
  if (shot > 0 && shot < 1) {
    const x = 1240 - shot * 360;
    const y = 150 + shot * 150;
    const trail = ctx.createLinearGradient(x, y, x + 150, y - 62);
    trail.addColorStop(0, "rgba(255,255,255,0.95)");
    trail.addColorStop(1, "rgba(255,120,130,0)");
    ctx.strokeStyle = trail;
    ctx.lineWidth = 2.4 * (1 - shot) + 0.6;
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.lineTo(x + 150, y - 62);
    ctx.stroke();
  }
}

function glitter(ctx, t) {
  const next = seeded(19);
  for (let i = 0; i < 130; i++) {
    const d = next() ** 1.25;
    const y = HORIZON + 5 + d * 300;
    const spread = 40 + d * 210;
    const x = MOON.x + (next() - 0.5) * spread * 2 + Math.sin(t / 210 + i * 7) * (4 + d * 14);
    const w = 5 + next() * 34 * (0.4 + d);
    const shine = Math.max(0, Math.sin(t / 150 + i * 2.3));
    ctx.fillStyle = `rgba(255,${90 + (shine * 120) | 0},${90 + (shine * 100) | 0},${(0.12 + shine * 0.6) * (1 - d * 0.75)})`;
    ctx.fillRect(x - w / 2, y, w, 1.2 + d * 1.6);
  }
}

function ripples(ctx, x, y, t, strength, count) {
  for (let i = 0; i < count; i++) {
    const life = (t / 900 + i / count) % 1;
    ctx.strokeStyle = `rgba(255,140,140,${(1 - life) * strength})`;
    ctx.lineWidth = 1.4;
    ctx.beginPath();
    ctx.ellipse(x, y, 10 + life * 90, 2 + life * 13, 0, 0, Math.PI * 2);
    ctx.stroke();
  }
}

function boat(ctx, bob) {
  ctx.save();
  ctx.translate(0, bob);
  const hull = new Path2D("M548 622 C575 634 610 640 650 641 L830 640 C860 638 884 630 904 615 C896 644 874 662 840 668 L622 669 C588 664 562 648 548 622 Z");
  ctx.fillStyle = linear(ctx, 620, 670, [[0, "#1c060c"], [1, "#050103"]]);
  ctx.fill(hull);
  ctx.strokeStyle = "rgba(255,128,122,0.9)";
  ctx.lineWidth = 2.2;
  ctx.stroke(new Path2D("M549 622 C575 634 610 640 650 641 L830 640 C860 638 884 630 903 616"));
  ctx.strokeStyle = "rgba(255,90,90,0.22)";
  ctx.lineWidth = 1.2;
  ctx.stroke(new Path2D("M566 642 C600 652 640 654 700 654 L838 653 C860 650 878 642 890 634"));

  const dark = "#070204";
  ctx.fillStyle = dark;
  ctx.fill(new Path2D("M662 640 C650 628 649 604 658 582 C664 563 676 550 691 546 C702 543 716 548 720 558 C725 572 716 590 714 606 C726 606 744 598 756 598 C768 599 774 607 770 615 C774 624 778 633 782 636 L798 638 C804 641 803 647 796 647 L766 647 C760 637 756 628 752 620 C738 626 722 634 708 636 C694 642 676 644 662 640 Z"));
  ctx.fill(new Path2D("M690 548 C688 541 690 535 694 531 C686 522 690 507 704 505 C718 504 726 515 723 527 C727 532 723 534 721 534 C721 541 715 545 708 544 L712 552 Z"));
  ctx.fill(new Path2D("M666 514 C684 506 690 508 688 503 C690 484 724 482 728 502 C728 508 736 508 752 511 C754 515 726 520 706 519 C688 519 664 519 666 514 Z"));
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.strokeStyle = dark;
  ctx.lineWidth = 15;
  ctx.stroke(new Path2D("M702 562 L716 590 L756 576"));
  ellipse(ctx, 759, 576, 8, 7, dark);

  ctx.strokeStyle = "rgba(255,132,124,0.85)";
  ctx.lineWidth = 1.8;
  ctx.stroke(new Path2D("M700 546 C712 547 721 553 721 561"));
  ctx.stroke(new Path2D("M714 606 C728 606 744 598 756 598 C768 599 773 607 770 615 C774 624 778 633 782 636 L797 638"));
  ctx.stroke(new Path2D("M716 507 C724 512 726 520 723 527 C727 532 723 534 721 534"));
  ctx.stroke(new Path2D("M728 502 C728 508 736 508 751 511"));
  ctx.stroke(new Path2D("M706 556 L722 584 L754 571"));
  ctx.restore();
}

function tackle(ctx, t, bob) {
  const bite = clamp((t - BITE) / 190);
  const pull = Math.sin(bite * Math.PI * 0.5);
  const grip = [756, 577 + bob];
  const control = [872, 420 + bob - pull * 14];
  const tip = [1012, 452 + bob + pull * 62];
  const point = (k) => [
    (1 - k) ** 2 * grip[0] + 2 * (1 - k) * k * control[0] + k * k * tip[0],
    (1 - k) ** 2 * grip[1] + 2 * (1 - k) * k * control[1] + k * k * tip[1],
  ];
  ctx.lineCap = "round";
  for (let i = 0; i < 22; i++) {
    ctx.strokeStyle = "#ffb2aa";
    ctx.lineWidth = 4.4 - i * 0.16;
    ctx.beginPath();
    ctx.moveTo(...point(i / 22));
    ctx.lineTo(...point((i + 1) / 22));
    ctx.stroke();
  }
  const float = [1062, 690 + pull * 14 + Math.sin(t / 130) * 2.4 * (1 - bite)];
  ctx.strokeStyle = "rgba(255,220,216,0.75)";
  ctx.lineWidth = 1.1;
  ctx.beginPath();
  ctx.moveTo(...tip);
  ctx.quadraticCurveTo((tip[0] + float[0]) / 2 + 22 * (1 - bite), (tip[1] + float[1]) / 2 + 20 * (1 - bite), float[0], float[1] - 6);
  ctx.stroke();
  ellipse(ctx, float[0], float[1] - 3, 13, 16, "rgba(255,59,65,0.22)");
  ellipse(ctx, float[0], float[1] - 3, 6, 9, "#ff3b41");
  ellipse(ctx, float[0], float[1] - 10, 3.4, 4, "#fff4f2");
  ripples(ctx, float[0], float[1] + 4, bite > 0 ? t * 1.8 : t * 0.6, bite > 0 ? 0.9 : 0.45, bite > 0 ? 4 : 2);
}

function fish(ctx, t) {
  const leap = clamp((t - BITE - 70) / 400);
  if (leap <= 0) return;
  const x = 1074 + leap * 110;
  const y = 694 - Math.sin(leap * Math.PI * 0.92) * 166;
  const next = seeded(41);
  for (let i = 0; i < 46; i++) {
    const angle = -Math.PI * (0.15 + next() * 0.7);
    const speed = 60 + next() * 190;
    const age = leap * 0.9;
    const dx = 1068 + Math.cos(angle) * speed * age;
    const dy = 694 + Math.sin(angle) * speed * age + 190 * age * age;
    if (dy < 696) ellipse(ctx, dx, dy, 1 + next() * 2.4, 1 + next() * 2.4, `rgba(255,206,202,${1 - leap})`);
  }
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(-1.05 + leap * 2);
  const body = new Path2D("M34 0 C24 -13 4 -15 -14 -8 L-32 -3 L-46 -15 C-42 -4 -42 4 -46 15 L-32 3 L-14 8 C4 14 24 11 34 0 Z");
  ctx.fillStyle = "#0a0305";
  ctx.fill(body);
  ctx.strokeStyle = "#ff9d96";
  ctx.lineWidth = 1.6;
  ctx.stroke(body);
  ctx.fillStyle = "#0a0305";
  ctx.fill(new Path2D("M-2 -12 L6 -23 L12 -11 Z"));
  ellipse(ctx, 21, -3, 2.4, 2.4, "#fff4f2");
  ctx.restore();
}

function wordmark() {
  const sprite = layer(520, 130);
  const ctx = sprite.getContext("2d");
  ctx.font = '700 58px Bahnschrift, "Segoe UI", sans-serif';
  ctx.textBaseline = "middle";
  const letters = [..."alsoRE"];
  const gap = 5;
  let x = 260 - letters.reduce((sum, c) => sum + ctx.measureText(c).width + gap, -gap) / 2;
  ctx.shadowColor = "rgba(255,40,48,0.9)";
  ctx.shadowBlur = 22;
  letters.forEach((c, i) => {
    ctx.fillStyle = i > 3 ? "#ff4a50" : "#fff";
    ctx.fillText(c, x, 65);
    x += ctx.measureText(c).width + gap;
  });
  return sprite;
}

function reflect(ctx, source, from, squash, top, depth, t, alpha, s, ty, dx) {
  const step = 5;
  for (let d = 0; d < depth; d += step) {
    const sway = Math.sin(d * 0.13 + t / 170) * (0.8 + d * 0.052) + Math.sin(d * 0.047 - t / 310) * d * 0.03;
    const sy = (from - d * squash) * s + ty;
    if (sy < 0) break;
    ctx.globalAlpha = alpha * (1 - d / depth);
    ctx.drawImage(source, 0, sy, source.width, step * s + 1, dx + sway * s, (top + d) * s + ty, source.width, step * s + 1);
  }
  ctx.globalAlpha = 1;
}

function makeScene(width, height) {
  const s = Math.min(Math.max(width / 1600, height / 900), width / 720);
  const tx = width / 2 - 820 * s;
  const ty = height / 2 - 585 * s;
  const place = (ctx) => ctx.setTransform(s, 0, 0, s, tx, ty);

  const still = layer(width, height);
  const back = still.getContext("2d");
  place(back);
  backdrop(back);

  const figure = layer(width, height);
  const drawing = figure.getContext("2d");
  place(drawing);
  boat(drawing, 0);

  const shade = layer(width, height);
  const dark = shade.getContext("2d");
  dark.fillStyle = radial(dark, width / 2, height / 2, Math.min(width, height) * 0.35, Math.hypot(width, height) * 0.6, [[0, "rgba(0,0,0,0)"], [1, "rgba(0,0,0,0.75)"]]);
  dark.fillRect(0, 0, width, height);

  const next = seeded(3);
  const stars = [];
  while (stars.length < 150) {
    const star = { x: -200 + next() * 2000, y: -120 + next() ** 1.4 * 560, size: 0.5 + next() ** 3 * 1.8, phase: next() * 6 };
    if (Math.hypot(star.x - MOON.x, star.y - MOON.y) > MOON.r + 14) stars.push(star);
  }

  const mist = layer(256, 16);
  const haze = mist.getContext("2d");
  haze.translate(128, 8);
  haze.scale(1, 0.06);
  haze.fillStyle = radial(haze, 0, 0, 0, 128, [[0, "rgba(255,120,130,0.28)"], [1, "rgba(255,120,130,0)"]]);
  haze.fillRect(-128, -128, 256, 256);

  const embers = Array.from({ length: 26 }, () => ({ x: 300 + next() * 1100, y: 470 + next() * 300, phase: next() * 6, rise: 8 + next() * 26, size: 0.8 + next() * 1.8 }));
  const name = wordmark();

  return (ctx, t) => {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(still, 0, 0);
    reflect(ctx, still, HORIZON - 1, 0.95, HORIZON, 320, t, 0.62, s, ty, 0);
    place(ctx);
    sky(ctx, t, stars);
    for (let i = 0; i < 3; i++) ctx.drawImage(mist, 300 + i * 310 + ((t / (26 + i * 9)) % 220), HORIZON - 52 + i * 15, 840, 52);
    for (let i = 0; i < 3; i++) {
      const x = 500 + t * 0.085 + i * 46;
      const y = 292 + i * 22 + Math.sin(t / 210 + i) * 6;
      const flap = Math.sin(t / 75 + i * 2) * 6;
      ctx.strokeStyle = "#1a0408";
      ctx.lineWidth = 2.4;
      ctx.beginPath();
      ctx.moveTo(x - 11, y - flap);
      ctx.quadraticCurveTo(x - 4, y - 3, x, y);
      ctx.quadraticCurveTo(x + 4, y - 3, x + 11, y - flap);
      ctx.stroke();
    }
    glitter(ctx, t);
    ripples(ctx, 726, WATERLINE + 2, t, 0.3, 3);

    const bob = Math.sin(t / 330) * 2.2;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    reflect(ctx, figure, WATERLINE, 1, WATERLINE + bob, 130, t, 0.5, s, ty, 0);
    const lean = -Math.sin(clamp((t - BITE) / 260) * Math.PI * 0.5) * 0.028;
    const pivot = [700 * s + tx, 650 * s + ty];
    ctx.translate(pivot[0], pivot[1] + bob * s);
    ctx.rotate(lean);
    ctx.drawImage(figure, -pivot[0], -pivot[1]);

    place(ctx);
    tackle(ctx, t, bob);
    fish(ctx, t);
    for (const ember of embers) {
      const y = ember.y - ((t / 1000) * ember.rise) % 60;
      ctx.globalAlpha = 0.25 + 0.6 * Math.abs(Math.sin(ember.phase + t / 240));
      ellipse(ctx, ember.x + Math.sin(ember.phase + t / 420) * 14, y, ember.size, ember.size, "#ff9d96");
    }
    const shown = ease(clamp((t - 180) / 560));
    ctx.globalAlpha = shown;
    const spread = 1 + (1 - shown) * 0.25;
    ctx.drawImage(name, 800 - 260 * spread, 781 + (1 - shown) * 14, 520 * spread, 130);
    ctx.globalAlpha = 1;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(shade, 0, 0);
  };
}

const PALETTE = ["#4a101c", "#8c1622", "#d9202b", "#ff5a60", "#ffaaa4", "#ffffff"];
const LINES = ["00401000  push ebp", "00401001  mov ebp, esp", "00401003  sub esp, 40h", "00401006  call 00402F10", "0040100B  test eax, eax", "0040100D  jz 00401042", "0040100F  xor ecx, ecx", "00401011  mov [ebp-4], ecx"];

function disassemble(frozen) {
  const { width, height } = frozen;
  const cell = Math.max(11, Math.round(width / 104));
  const cols = Math.ceil(width / cell);
  const rows = Math.ceil(height / cell);
  const small = layer(cols, rows);
  const c = small.getContext("2d", { willReadFrequently: true });
  c.drawImage(frozen, 0, 0, cols, rows);
  const data = c.getImageData(0, 0, cols, rows).data;

  const sprites = PALETTE.map((color) =>
    [...GLYPHS].map((char) => {
      const sprite = layer(cell * 2, cell * 2);
      const g = sprite.getContext("2d");
      g.font = `700 ${cell * 1.25}px "Cascadia Mono", Consolas, monospace`;
      g.textAlign = "center";
      g.textBaseline = "middle";
      g.fillStyle = color;
      g.fillText(char, cell, cell);
      return sprite;
    }),
  );

  const field = layer(width, height);
  const art = field.getContext("2d");
  art.fillStyle = "#000";
  art.fillRect(0, 0, width, height);
  const glyphs = [];
  for (let y = 0; y < rows; y++) {
    for (let x = 0; x < cols; x++) {
      const i = (y * cols + x) * 4;
      const light = data[i] * 0.6 + data[i + 1] * 0.25 + data[i + 2] * 0.15;
      if (light < 24 && Math.random() > 0.02) continue;
      const pale = data[i + 1] > 120 ? 2 : data[i + 1] > 70 ? 1 : 0;
      const level = pale ? 3 + pale : light > 90 ? 3 : light > 55 ? 2 : light > 32 ? 1 : 0;
      const image = sprites[level][(Math.random() * GLYPHS.length) | 0];
      const px = x * cell + cell / 2;
      const py = y * cell + cell / 2;
      art.drawImage(image, px - cell, py - cell);
      if (light > 30) glyphs.push({ x: px, y: py, image, speed: 0.3 + Math.random() ** 2 * 2.4 });
    }
  }
  const most = 2600;
  const keep = glyphs.length > most ? glyphs.filter((_, i) => i % Math.ceil(glyphs.length / most) === 0) : glyphs;
  return { field, glyphs: keep, cell, sprites };
}

export function playSplash(canvas, done) {
  const ratio = Math.min(1, 1440 / window.innerWidth);
  const width = Math.round(window.innerWidth * ratio);
  const height = Math.round(window.innerHeight * ratio);
  const ctx = canvas.getContext("2d", { alpha: true });
  canvas.width = width;
  canvas.height = height;
  canvas.style.background = "#000";
  const scene = makeScene(width, height);
  const frozen = layer(width, height);
  scene(frozen.getContext("2d"), CODE);
  const code = disassemble(frozen);
  let frame = 0;
  let start = 0;
  let over = false;
  const finish = () => {
    if (over) return;
    over = true;
    canvas.style.transform = "";
    done();
  };

  const draw = (now) => {
    start ||= now;
    const t = now - start;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = "source-over";

    if (t < CODE) {
      canvas.style.transform = `scale(${1 + 0.06 * ease(clamp(t / CODE))})`;
      scene(ctx, t);
    } else if (t < BLAST) {
      canvas.style.transform = "scale(1.06)";
      const { field, cell, sprites } = code;
      const sweep = Math.round(ease(clamp((t - CODE) / (BLAST - CODE - 40))) * (width + cell));
      const cut = Math.max(0, Math.min(width, sweep));
      if (cut > 0) ctx.drawImage(field, 0, 0, cut, height, 0, 0, cut, height);
      if (cut < width) ctx.drawImage(frozen, cut, 0, width - cut, height, cut, 0, width - cut, height);
      for (let i = 0; i < 90; i++) {
        const x = Math.floor((sweep - Math.random() * cell * 9) / cell) * cell;
        const y = Math.floor((Math.random() * height) / cell) * cell;
        ctx.drawImage(sprites[4 + (i % 2)][(Math.random() * GLYPHS.length) | 0], x - cell / 2, y - cell / 2);
      }
      ctx.globalCompositeOperation = "lighter";
      const beam = ctx.createLinearGradient(sweep - 140, 0, sweep + 6, 0);
      beam.addColorStop(0, "rgba(255,40,48,0)");
      beam.addColorStop(0.95, "rgba(255,70,78,0.55)");
      beam.addColorStop(1, "rgba(255,255,255,0.95)");
      ctx.fillStyle = beam;
      ctx.fillRect(sweep - 140, 0, 146, height);
      ctx.globalCompositeOperation = "source-over";
      const size = Math.max(13, width / 88);
      ctx.font = `600 ${size}px "Cascadia Mono", Consolas, monospace`;
      ctx.textBaseline = "top";
      const typed = ((t - CODE) / (BLAST - CODE)) * LINES.length;
      LINES.slice(0, Math.ceil(typed)).forEach((line, i) => {
        ctx.fillStyle = "#000";
        ctx.fillRect(size * 1.6, size * (1.6 + i * 1.55), size * 16, size * 1.5);
        ctx.fillStyle = i % 3 === 0 ? "#ff5a60" : "#fff";
        ctx.fillText(line.slice(0, Math.round(line.length * clamp(typed - i) ** 0.5)), size * 2, size * (1.75 + i * 1.55));
      });
    } else if (t < REVEAL) {
      const p = clamp((t - BLAST) / (REVEAL - BLAST));
      const shake = Math.max(0, 1 - p * 3.2) * 14;
      canvas.style.transform = `translate(${(Math.random() - 0.5) * shake}px, ${(Math.random() - 0.5) * shake}px) scale(1.06)`;
      const { glyphs, cell } = code;
      const cx = width / 2;
      const cy = height / 2;
      const push = p ** 2.3 * 5.5;
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, width, height);
      for (const g of glyphs) {
        const k = 1 + push * g.speed;
        const x = cx + (g.x - cx) * k;
        const y = cy + (g.y - cy) * k;
        if (x < -40 || y < -40 || x > width + 40 || y > height + 40) continue;
        const size = cell * 2 * (1.1 + p * p * g.speed * 2);
        ctx.drawImage(g.image, x - size / 2, y - size / 2, size, size);
      }
      for (const [lag, color] of [[0, "255,80,88"], [0.16, "255,210,206"]]) {
        const q = clamp((p - lag) / (1 - lag));
        if (!q) continue;
        ctx.strokeStyle = `rgba(${color},${(1 - q) * 0.9})`;
        ctx.lineWidth = 2 + (1 - q) * 22;
        ctx.beginPath();
        ctx.arc(cx, cy, ease(q) * Math.hypot(width, height) * 0.62, 0, Math.PI * 2);
        ctx.stroke();
      }
      const w = clamp((t - (WHITE - 160)) / (REVEAL - WHITE + 160));
      if (w > 0) {
        const reach = Math.max(1, w * w * Math.hypot(width, height));
        ctx.fillStyle = radial(ctx, cx, cy, 0, reach, [[0, "#fff"], [0.7, "rgba(255,255,255,0.96)"], [1, "rgba(255,255,255,0)"]]);
        ctx.fillRect(0, 0, width, height);
        ctx.globalAlpha = clamp((w - 0.65) / 0.35);
        ctx.fillStyle = "#fff";
        ctx.fillRect(0, 0, width, height);
      }
    } else {
      canvas.style.transform = "";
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
