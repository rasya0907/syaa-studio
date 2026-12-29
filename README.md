<p align="center">
  <img src="assets/icons/syaa-hub-banner.png" width="640" alt="Syaa Hub">
</p>

<p align="center">
  <img src="assets/icons/syaa-studio-256.png" width="120" alt="Syaa Studio icon">
</p>

<h1 align="center">Syaa Studio</h1>

<p align="center"><b>Roblox Studio native di HP kamu. Build, share, create — together.</b></p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Android%20arm64-3DDC84?logo=android&logoColor=white" alt="Android arm64">
  <img src="https://img.shields.io/badge/License-GPL--3.0-blue" alt="GPL-3.0">
  <img src="https://img.shields.io/badge/MCP-82%20tools-2447E0" alt="MCP 82 tools">
  <img src="https://img.shields.io/badge/Themes-16%20built--in-F4EAD8" alt="16 themes">
  <img src="https://img.shields.io/badge/Powered%20by-Syaa%20Hub-0B0B10" alt="Powered by Syaa Hub">
</p>

**Syaa Studio** adalah editor Roblox Studio native buat Android dari
**Syaa Hub**: buka, edit, dan simpan place langsung dari HP, tekan Play dan
jalankan dengan Luau, physics, karakter, dan GUI beneran — tanpa PC, tanpa
Wine. Default landscape 16:9, UI sentuh penuh, 16 tema bawaan, dan bisa
dikendalikan AI lewat MCP.

> Syaa Studio adalah fork open source dari
> [rustudio](https://github.com/rustudio-org/rustudio), dilisensikan di bawah
> [GPL-3.0](LICENSE) yang sama. Seluruh kredit engine/editor untuk proyek
> rustudio dan kontributornya — lihat [CREDITS.md](CREDITS.md) dan
> [README upstream](docs/UPSTREAM-README.md). Syaa Studio tidak berafiliasi
> dengan Roblox Corporation maupun rustudio.

## Fitur utama

- **Editor penuh di HP** — Explorer, Properties, Output, Asset Manager,
  move/scale/rotate, terrain brushes, Animation Editor, Command Palette,
  undo/redo, dan shortcut ala Studio.
- **Play beneran** — Play/Run dengan server + client terpisah, multi-client
  playtesting, Device Simulator, dan remotes.
- **Script editor** — syntax highlighting, autocomplete Code Assist, mode Vim
  opsional, inspector bytecode Luau.
- **File & sync** — `.rbxl`/`.rbxlx` place, `.rbxm`/`.rbxmx` model, import
  FBX/OBJ, project folder dan File Sync ala Rojo/Argon.
- **Akun Roblox & Team Create** — buka, simpan, publish place, DataStore,
  dan join Team Create live. Login **hanya pakai kode** cross-device
  ("Sign in with your browser") — tidak ada opsi tempel cookie sama sekali.
- **Mobile-first** — default landscape 16:9, Virtual Cursor, floating
  keyboard, pinch-to-scale, support keyboard/mouse USB & Bluetooth.
- **Privasi** — telemetry mobile opt-in (default mati), update checker
  upstream mati sampai fork ini punya feed rilis sendiri.

## Tema: lengkap, lebih lengkap dari aslinya

Ganti tampilan di **Settings > Appearance > Tema UI** — semua tema tampil
dengan preview swatch warna, tap langsung ganti dan tersimpan. Total
**16 tema UI bawaan**: 8 tema Syaa Hub baru plus semua tema upstream tetap
dipertahankan.

| Tema Syaa Hub | Karakter |
| --- | --- |
| **Syaa Hub** (default) | Hitam, cream, royal blue, aksen blue-chrome |
| Liquid Glass | Kaca bening, aksen biru muda |
| Dark Neon | Gelap dengan glow neon |
| Claymorphism | Lembut, membulat, pastel |
| Neo-Brutalism | Kontras keras, border tegas |
| Minimal Swiss | Bersih, tipografi kuat |
| Gradient Mesh | Gradasi warna mengalir |
| Formal Corporate | Rapi dan profesional |

Tema upstream yang tetap ada: Studio Dark, Studio Light, Catppuccin Mocha,
One Dark Pro, Rosé Pine, Rose Vampire, Retro 2013, dan High Contrast —
masing-masing lengkap dengan tema script pasangannya.

## MCP: support semua AI

Syaa Studio punya **MCP server bawaan dengan 82 tools** (grup Read / Edit /
Play / Places / Live, Live default mati) memakai protokol MCP standar
(Streamable HTTP + OAuth/bearer). Syaratnya satu: **klien AI kamu harus
mendukung MCP remote HTTP** (OAuth atau header bearer). Klien yang hanya
mendukung MCP lokal stdio perlu bridge/proxy lokal dulu, tidak bisa langsung.

Klien yang bisa nyambung, dan caranya:

| Klien AI | Cara koneksi |
| --- | --- |
| **Muse** (muse.ai) | Tambah custom connector / MCP server remote, tempel URL endpoint, approve OAuth di panel MCP Syaa Studio |
| **ChatGPT** | Settings > Connectors (Developer Mode) > Add custom connector, tempel URL endpoint |
| **Claude / Muse** | JSON `mcpServers`, atau CLI `claude mcp add --transport http` |
| **Qwen** (Qwen Code / Qwen-Agent) | Konfigurasi MCP `mcpServers` dengan URL endpoint + header Authorization kalau token aktif |
| **Gemini** (Gemini CLI) | `mcpServers` di `settings.json` dengan `httpUrl` = URL endpoint |
| **DeepSeek** | Aplikasi chat DeepSeek belum punya klien MCP bawaan — pakai klien pihak ketiga yang support MCP (mis. Cline/Cherry Studio) dengan model DeepSeek, lalu tempel JSON generik |
| **Cursor** | Settings > MCP > Add server, tempel JSON `mcpServers` |
| **VS Code** | Simpan JSON `servers` sebagai `.vscode/mcp.json`, lalu Start server |
| **Windsurf** | `serverUrl` = URL endpoint di `mcp_config.json` |
| **Klien MCP generik** | JSON `mcpServers` standar, atau URL + header Authorization |

Cara pakai:

1. Buka place di Syaa Studio, buka panel **MCP** di top bar, aktifkan server.
2. Tab **Connect** menyediakan URL endpoint, JSON `mcpServers`, preset
   VS Code, preset Cursor/Muse, dan panduan per klien — tinggal tap **Copy**.
3. Tempel ke klien AI kamu, approve koneksinya di panel Syaa Studio, selesai.

Contoh konfigurasi generik:

```json
{
  "mcpServers": {
    "syaa-studio": {
      "type": "http",
      "url": "https://<relay>/__mcp/<session_id>"
    }
  }
}
```

Jaga token tetap rahasia: jangan tempel token ke chat publik, dan regenerate
kalau pernah terekspos. Relay saat ini masih memakai relay upstream;
relay milik Syaa Hub menyusul.

### Permission MCP: AI tahu batasannya

Kamu yang menentukan AI boleh apa, di panel **MCP > Permissions**. Ada
preset cepat, dan toggle per grup untuk campuran kustom:

| Preset | Read | Edit | Play | Places | Live | Konfirmasi |
| --- | --- | --- | --- | --- | --- | --- |
| **Hanya Lihat** (`view_only`) | ✅ | — | — | — | — | Setiap perubahan |
| **Edit Aman** (`safe_edit`) | ✅ | ✅ | ✅ | — | — | Setiap perubahan |
| **Full kecuali Live** (`full_except_live`, default) | ✅ | ✅ | ✅ | ✅ | — | Tulis Live |
| **Full** (`full`) | ✅ | ✅ | ✅ | ✅ | ✅ | Tulis Live |

| Grup | Isinya | Default |
| --- | --- | --- |
| **Read** — Lihat place | Pohon Explorer, properties, source script, Output, screenshot, profiler, status Team Create | Nyala |
| **Edit** — Edit place | Properties, script, instance, Luau di DataModel edit, project/model, plugin, undo | Nyala |
| **Play** — Play & input | Play / Run / Stop, Luau di Play, tombol/klik, kamera | Nyala |
| **Places** — Buka & simpan place | Buka file/place Roblox/Team Create, simpan salinan, upload asset, kelola badge | Nyala |
| **Live** — Tulis Live Team Create | Edit yang langsung terlihat semua kolaborator, commit/buang draft script | **Mati** |

AI membaca batasan aktifnya sendiri: `session_info` mengembalikan
`mcp.permissions` berisi preset aktif (atau `custom`), tiap grup
nyala/mati + deskripsinya, kebijakan konfirmasi, dan cara mengubahnya.
Kalau AI memanggil tool dari grup yang mati, error-nya menyebut permission
yang kurang dan panel tempat mengaktifkannya — AI diminta tidak mengulang
sebelum kamu mengaktifkannya. Live sengaja mati secara default dan hanya
nyala lewat preset Full atau switch Live sendiri; bahkan preset Full tetap
meminta konfirmasi sebelum menulis ke Live Team Create.

## Install APK (Android)

1. Buka tab **Actions** repo ini, pilih workflow **Android APK**, run
   terakhir yang hijau.
2. Download artifact `rustudio-android-arm64-v8a` (nama artifact masih
   mengikuti workflow upstream; isinya APK Syaa Studio), ekstrak, install
   `syaa-studio-*-arm64-v8a.apk`.
3. Izinkan install dari sumber tersebut kalau Android meminta. Package id
   `id.syaahub.studio`, jadi bisa berdampingan dengan aplikasi lain.
4. Pertama dibuka, aplikasi mengunduh konten Roblox dari CDN resmi Roblox.

Build saat ini ditandatangani debug key (proof build). Keystore rilis resmi
menyusul sebelum distribusi luas.

## Build dari source

Android (tanpa Gradle, langsung SDK/NDK):

```sh
# butuh Rust, Android SDK 35, NDK 27, JDK 17
tools/android/build-apk.sh            # arm64-v8a
tools/android/build-apk.sh --x86_64   # emulator
```

Output: `target/android/syaa-studio-<version>-<abi>.apk`. Di CI, workflow
**Android APK** (manual dispatch) membangun APK arm64 yang sama.

Desktop (Linux/Windows/macOS) mengikuti cara upstream — lihat
[docs/DEVELOPING.md](docs/DEVELOPING.md) dan
[README upstream](docs/UPSTREAM-README.md).

## Apa yang diubah fork ini

- Nama aplikasi **Syaa Studio**, package id `id.syaahub.studio`, logo
  SYAA HUB STUDIO (adaptive icon + monochrome, wadah rounded di semua UI),
  rebrand UI menyeluruh, banner logo di Settings dan README.
- Login Roblox hanya kode cross-device; opsi paste cookie dihapus total.
- 8 tema bawaan baru (total 16 tema UI) dengan picker swatch di Settings,
  default tema Syaa Hub.
- Default landscape 16:9 di Android.
- Panel MCP berbranding Syaa Studio dengan preset koneksi semua klien AI.
- Telemetry mobile opt-in (default mati), update checker default mati.
- Internal engine tidak di-rename, supaya merge upstream tetap ringan dan
  data/login user tidak putus.

## Credits & lisensi

Syaa Studio berdiri di atas [rustudio](https://github.com/rustudio-org/rustudio)
oleh para kontributornya — terima kasih. README asli upstream dipertahankan
utuh di [docs/UPSTREAM-README.md](docs/UPSTREAM-README.md), atribusi lengkap
di [CREDITS.md](CREDITS.md). Logo Syaa Hub: design by Syaa.

Dilisensikan di bawah [GPL-3.0](LICENSE): fork dan build redistribusi wajib
open source, mempertahankan atribusi copyright, dan menyatakan modifikasi.

Syaa Studio tidak berafiliasi dengan, didukung, atau disponsori oleh Roblox
Corporation. Roblox dan Roblox Studio adalah merek dagang Roblox Corporation.

<p align="center"><b>Build. Share. Create. Together. Powered by Syaa Hub.</b></p>
