# alsoRE

**Reverse engineering, angarya olmadan.** Araçlarını ve eklentilerini kurar, dosyanın içine bakar, gerekirse Windows
Sandbox'ta çalıştırıp ne yaptığını raporlar, kod agentlarını ve yerel modellerini aynı düzene bağlar.

[İndir (Windows)](https://github.com/papiniz/alsoRE/releases/latest/download/alsoRE-Setup.exe) ·
[Web sitesi](https://papiniz.github.io/alsoRE/) ·
[English](README.en.md)

![Uygulama mağazası](docs/img/store.png)

## Neler var

- **Mağaza:** winget ile kurulan 1400'den fazla araç, dil ve derleyici; x64dbg, IDA, Ghidra gibi araçlar için 1300'den
  fazla eklenti; hazır kitler.
- **Dosya inceleme:** özetler, bölümler, entropi, import'lar, dizgeler, packer ipuçları, VirusTotal; tek tıkla IDA,
  Ghidra ya da x64dbg.
- **Sandbox analizi:** süreçler, komutlar, dosya ve kayıt defteri değişiklikleri, ağa gönderilen veri.
- **Agentlar:** Claude Code, Codex, OpenCode ve Antigravity için MCP sunucuları, 1600'den fazla skill, slash komutları,
  hafıza, kota ve IDE paneli.
- **Modeller:** Hugging Face'ten GGUF modelleri ve yerel sohbet.

Arayüz Türkçe, İngilizce, Almanca ve Rusça.

| Dosya inceleme | MCP ve skiller |
|---|---|
| ![Dosya inceleme](docs/img/triage.png) | ![MCP ve skill havuzu](docs/img/pool.png) |
| **Yerel modeller** | **Süreç ağacı** |
| ![Modeller](docs/img/models.png) | ![Süreç ağacı](docs/img/processes.png) |

## Sandbox analizi

**Sandbox'ta analiz et** dosyayı taze bir Windows Sandbox içinde çalıştırır ve canlı rapor çıkarır. Önemliler sekmesi
kalıcılık, veri gönderme, gizlenmiş komut, bırakılan program gibi bulguları MITRE ATT&CK koduyla gösterir. Varsayılan
mod sahte internettir: Sandbox'ın ağ kartı yoktur ve hiçbir şey dışarı çıkmaz.

| Önemliler | Ağ |
|---|---|
| ![Davranış raporu](docs/img/report.png) | ![Ağ sekmesi](docs/img/network.png) |

Ekran görüntülerinde örnek veri kullanılmıştır.

## Bilmen gerekenler

- İzlemeli analiz için Windows Sandbox özelliği açık bir Windows Pro, Enterprise veya Education gerekir.
- Örnek izleyiciyle aynı yetkide çalışır ve onu bozabilir. Boş rapor dosyanın temiz olduğunu göstermez.
- Sanal makine izlerinin bir kısmı gizlenir; işlemci, WMI donanım bilgisi ve Sandbox kullanıcı adı gizlenemez.
- "Gerçek internet" modunda dosya senin IP adresinle dışarı çıkabilir ve HTTPS içeriği çözülmez.
- Kurulum dosyasında henüz kod imzası yok; Windows SmartScreen uyarabilir.
- Yalnızca incelemeye yetkili olduğun yazılımlarda kullan.

## Lisans

[PolyForm Noncommercial 1.0.0](LICENSE.md). Kişisel, eğitim ve araştırma kullanımı serbesttir; ticari kullanım ve satış
izne bağlıdır. Katalogdaki üçüncü taraf araçlar, eklentiler ve skiller kendi lisanslarıyla gelir.

## Derleme

Rust (MSVC), Node 24, pnpm ve WebView2 gerekir.

```powershell
pnpm install
```
```powershell
pnpm setup
```

Ayrıntılar [README.en.md](README.en.md) dosyasında.
