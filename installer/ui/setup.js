const TEXT = {
  tr: { title: "alsoRE'yi kur", upgradeTitle: "alsoRE'yi güncelle", lead: "Tersine mühendislik masanız: araçlar, eklentiler, modeller ve agentlar tek yerde.", folder: "Kurulum klasörü", browse: "Değiştir", shortcut: "Masaüstüne kısayol koy", openAfter: "Bitince alsoRE'yi aç", install: "Kur", upgrade: "Güncelle", installing: "Kuruluyor", wait: "Dosyalar yerleştiriliyor. Bu pencereyi kapatmayın.", done: "Hazır", doneLead: "alsoRE kuruldu.", launch: "alsoRE'yi aç", finish: "Bitir", failed: "Kurulum tamamlanamadı", retry: "Tekrar dene", classic: "Klasik kurulumu aç", running: "alsoRE şu an açık. Kurulum sırasında kapatılacak.", missing: "Bu derlemede kurulacak dosya yok." },
  en: { title: "Install alsoRE", upgradeTitle: "Update alsoRE", lead: "Your reverse engineering desk: tools, plugins, models and agents in one place.", folder: "Install folder", browse: "Change", shortcut: "Add a desktop shortcut", openAfter: "Open alsoRE when finished", install: "Install", upgrade: "Update", installing: "Installing", wait: "Putting files in place. Keep this window open.", done: "Ready", doneLead: "alsoRE is installed.", launch: "Open alsoRE", finish: "Finish", failed: "Setup could not finish", retry: "Try again", classic: "Open the classic installer", running: "alsoRE is open. It will be closed during setup.", missing: "This build carries nothing to install." },
  de: { title: "alsoRE installieren", upgradeTitle: "alsoRE aktualisieren", lead: "Ihr Reverse-Engineering-Arbeitsplatz: Werkzeuge, Plugins, Modelle und Agenten an einem Ort.", folder: "Installationsordner", browse: "Ändern", shortcut: "Verknüpfung auf dem Desktop", openAfter: "alsoRE danach öffnen", install: "Installieren", upgrade: "Aktualisieren", installing: "Wird installiert", wait: "Dateien werden kopiert. Fenster geöffnet lassen.", done: "Fertig", doneLead: "alsoRE ist installiert.", launch: "alsoRE öffnen", finish: "Beenden", failed: "Installation fehlgeschlagen", retry: "Erneut versuchen", classic: "Klassischen Installer öffnen", running: "alsoRE läuft und wird während der Installation geschlossen.", missing: "Dieser Build enthält nichts zu installieren." },
  ru: { title: "Установка alsoRE", upgradeTitle: "Обновление alsoRE", lead: "Рабочее место реверс-инженера: инструменты, плагины, модели и агенты в одном месте.", folder: "Папка установки", browse: "Изменить", shortcut: "Ярлык на рабочем столе", openAfter: "Открыть alsoRE после установки", install: "Установить", upgrade: "Обновить", installing: "Установка", wait: "Копируются файлы. Не закрывайте окно.", done: "Готово", doneLead: "alsoRE установлен.", launch: "Открыть alsoRE", finish: "Закрыть", failed: "Не удалось установить", retry: "Повторить", classic: "Открыть обычный установщик", running: "alsoRE запущен и будет закрыт во время установки.", missing: "В этой сборке нечего устанавливать." },
};

const { invoke } = window.__TAURI__.core;
const appWindow = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);
const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
let lang = TEXT[navigator.language.slice(0, 2)] ? navigator.language.slice(0, 2) : "en";
let info = { upgrade: false, running: false, ready: true };
let busy = false;

function translate() {
  const t = TEXT[lang];
  document.documentElement.lang = lang;
  $("lang").value = lang;
  for (const node of document.querySelectorAll("[data-t]")) node.textContent = t[node.dataset.t];
  if (info.upgrade) {
    document.querySelector("#welcome h1").textContent = t.upgradeTitle;
    $("install").textContent = t.upgrade;
  }
  if (!$("open").checked) $("launch").textContent = t.finish;
  const notice = !info.ready ? t.missing : info.running ? t.running : "";
  $("notice").textContent = notice;
  $("notice").hidden = !notice;
}

function show(screen) {
  for (const node of document.querySelectorAll(".screen")) node.hidden = node.id !== screen;
}

const byte = () => Math.floor(Math.random() * 256).toString(16).padStart(2, "0").toUpperCase();

let ticker = 0;
function dump(on) {
  clearInterval(ticker);
  if (!on || calm) return;
  const lines = [];
  let address = 0x140001000;
  ticker = setInterval(() => {
    lines.push(`${address.toString(16).toUpperCase()}  ${Array.from({ length: 12 }, byte).join(" ")}`);
    address += 12;
    if (lines.length > 4) lines.shift();
    $("hex").textContent = lines.join("\n");
  }, 90);
}

function burst() {
  if (calm) return;
  const canvas = $("bytes");
  const ctx = canvas.getContext("2d");
  const scale = devicePixelRatio || 1;
  canvas.width = innerWidth * scale;
  canvas.height = innerHeight * scale;
  ctx.scale(scale, scale);
  const parts = Array.from({ length: 150 }, (_, i) => {
    const angle = Math.random() * Math.PI * 2;
    const speed = 180 + Math.random() * 520;
    return { text: byte(), red: i % 4 === 0, vx: Math.cos(angle) * speed, vy: Math.sin(angle) * speed };
  });
  let start = 0;
  const draw = (now) => {
    start ||= now;
    const s = (now - start) / 1000;
    ctx.clearRect(0, 0, innerWidth, innerHeight);
    ctx.font = '13px "Cascadia Mono", Consolas, monospace';
    for (const p of parts) {
      ctx.globalAlpha = Math.max(0, 1 - s / 1.1);
      ctx.fillStyle = p.red ? "#e5090f" : "#fff";
      ctx.fillText(p.text, 190 + p.vx * s, 330 + p.vy * s + 240 * s * s);
    }
    if (s < 1.1) requestAnimationFrame(draw);
    else ctx.clearRect(0, 0, innerWidth, innerHeight);
  };
  requestAnimationFrame(draw);
}

async function install() {
  busy = true;
  $("close").disabled = true;
  show("progress");
  dump(true);
  try {
    await Promise.all([invoke("install", { dir: $("dir").value.trim(), shortcut: $("shortcut").checked }), new Promise((r) => setTimeout(r, 1400))]);
    show("done");
    translate();
    burst();
  } catch (error) {
    $("error").textContent = String(error);
    show("failed");
  }
  dump(false);
  busy = false;
  $("close").disabled = false;
}

$("lang").addEventListener("change", (e) => { lang = e.target.value; translate(); });
$("minimize").addEventListener("click", () => appWindow.minimize());
$("close").addEventListener("click", () => { if (!busy) appWindow.close(); });
$("install").addEventListener("click", install);
$("retry").addEventListener("click", () => show("welcome"));
$("classic").addEventListener("click", () => invoke("classic").then(() => appWindow.close()));
$("launch").addEventListener("click", () => {
  if (!$("open").checked) return appWindow.close();
  invoke("launch", { dir: $("dir").value.trim() }).catch((e) => { $("error").textContent = String(e); show("failed"); });
});
$("browse").addEventListener("click", async () => {
  const picked = await window.__TAURI__.core.invoke("plugin:dialog|open", { options: { directory: true } });
  if (typeof picked === "string") $("dir").value = picked.replace(/[\\/]+$/, "") + (/alsoRE$/i.test(picked) ? "" : "\\alsoRE");
});
addEventListener("contextmenu", (e) => { if (e.target.tagName !== "INPUT") e.preventDefault(); });

invoke("info").then((data) => {
  info = data;
  $("dir").value = data.dir;
  $("version").textContent = `v${data.version}`;
  $("install").disabled = !data.ready;
  translate();
});
translate();
