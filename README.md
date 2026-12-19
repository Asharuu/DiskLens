<div align="center">

# DiskLens

### Native Windows disk space analyzer, folder explainer, and 3-zone safe cleanup advisor written in Rust.

**Single standalone Windows executable (3.33 MB) with zero Python or Node.js runtime dependencies and hard-coded Windows system protection.**

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6?style=flat-square)](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskfreespaceexw)
[![Rust](https://img.shields.io/badge/Rust-Edition%202024-DEA584?style=flat-square)](Cargo.toml)
[![UI](https://img.shields.io/badge/UI-egui%20%2F%20eframe%200.31-3B82F6?style=flat-square)](Cargo.toml)
[![License](https://img.shields.io/badge/License-MIT-22C55E?style=flat-square)](LICENSE)

**[English](#english) · [Bahasa Indonesia](#bahasa-indonesia)**

<code>cargo build --release</code>

</div>

---

<a id="english"></a>
## English

**[Features](#en-features) · [Tutorial](#en-tutorial) · [Shortcuts](#en-shortcuts) · [Architecture](#en-architecture) · [FAQ](#en-faq)**

<a id="en-features"></a>
### Features

| Category | Technical Details |
| :--- | :--- |
| **Drive Capacity Monitor** | Enumerates connected Windows drives via Win32 `GetLogicalDrives`, `GetDriveTypeW`, `GetDiskFreeSpaceExW`, and `GetVolumeInformationW`, displaying volume label, filesystem type, used/free capacity bars, and low-space indicators (`<25%` warning, `<10%` critical). |
| **Multi-Threaded Disk Explorer** | Parallel directory tree scanner powered by `rayon` and `walkdir` running on a background thread with `mpsc` channels. Shows live scanned file/folder/byte counters, supports instant **Cancel**, skips NTFS junctions/reparse-point directories to avoid loops or double counting, sorts largest items first, and supports picking any custom folder via native dialog (`rfd`). |
| **Smart Cleanup Advisor (3 Safety Zones)** | Automatically classifies known caches and leftovers into **Green (Safe to Delete)**: `%TEMP%`, Chrome/Edge/Brave caches, NPM/Pip caches, Windows Update & Delivery Optimization, GPU shader caches; **Yellow (Review Needed)**: Chrome `.old`/`.corrupted` profiles, CapCut render/proxy cache, Spotify offline cache, Downloads installers older than 30 days; and **Red (System Protected)**: `C:\Windows`, `pagefile.sys`, `hiberfil.sys`, and `System Volume Information`. |
| **Folder Explainer** | Built-in knowledge base (15 known Windows, browser, GPU, and developer directories) plus 5 heuristic path rules (`cache`/`temp`, `.old`/`.corrupted`, `node_modules`/`target`/`dist`, Windows OS subpaths). Answers what owns a directory, what happens if deleted, and whether it is safe to clean. |
| **One-Click Safe Cleaner** | Enforces hard-coded Red-Zone protection inside `delete_target_path` before touching the filesystem. Defaults to moving items to the Windows Recycle Bin (`trash` crate), supports Permanent Delete only after explicit confirmation checkbox, preserves `%TEMP%` root directories, skips locked files safely, and includes a Win32 `SHEmptyRecycleBinW` action. |
| **Persistent Cleanup History** | Reads and writes `cleanup_history.json` (retaining full schema compatibility with DiskLens v1 logs), tracking all-time reclaimed space, session count, deleted file count, deletion method, and per-path breakdowns up to 100 sessions. |

<a id="en-tutorial"></a>
### Tutorial & Usage

#### 1. Installation

**Option A: Prebuilt Binary (Recommended)**
1. Download `DiskLens.exe` from [Releases](../../releases) (or use the compiled `DiskLens.exe` in the project root).
2. Double-click `DiskLens.exe` to launch directly. No Python, Node.js, or installer required.

**Option B: Build from Source**
Requires Rust 1.85+ (Edition 2024) on Windows:

```powershell
git clone https://github.com/Asharuu/DiskLens.git
cd DiskLens
cargo test
cargo build --release
```

The standalone release executable is generated at `target\release\DiskLens.exe` (with `disklens.ico` embedded automatically when `llvm-windres` or `windres` is in `PATH`).

#### 2. Basic Scenario: Safe Cleanup via Smart Advisor
1. Launch `DiskLens.exe`. DiskLens immediately reads drive stats and scans known caches in the background.
2. Stay on the **Smart Advisor** tab and review items listed under **Green: Safe to Delete** (checked by default).
3. Click **Explain** on any path chip to inspect its owner and deletion impact, or **Explorer** to view it in Windows File Explorer.
4. Click **Clean Selected...** in the bottom bar.
5. In the confirmation modal, choose **Move to Windows Recycle Bin** (restorable default) or switch to **Permanent Delete** and tick the confirmation box.
6. Click the confirm button. Once finished, review reclaimed space and click **Done & Refresh**.

#### 3. Advanced Scenario: Inspecting a Custom Folder in Disk Explorer
1. Click **Pick Folder...** in the top bar (or switch to **Disk Explorer** via `Ctrl + 2`).
2. Select any directory on any drive. DiskLens scans it on worker threads while displaying live file/folder/byte progress.
3. Click **Cancel Scan** at any time to stop a deep scan and inspect partial results.
4. Use the filter box to search items, click any folder name to drill down, click **`?`** to run the Folder Explainer, or click **Clean** on non-protected items.

#### 4. Failsafe & Troubleshooting

| Symptom | Cause | Resolution |
| :--- | :--- | :--- |
| **Free space did not increase immediately after cleanup** | Files were moved to Windows Recycle Bin. | Click **Empty Recycle Bin Now** in the completion dialog or **Empty Recycle Bin** on the **Cleanup History** tab. |
| **Some browser cache files were skipped** | Chrome, Edge, or Brave is still running and holding file locks. | Close all browser windows (including background tray processes), press `F5`, and re-run cleanup. |
| **Delete button shows `Locked` or reports `blocked`** | Target matches the Red-Zone protection barrier (`C:\Windows`, drive root, `pagefile.sys`, `hiberfil.sys`, `System Volume Information`, user profile root). | Protection is intentional and cannot be bypassed inside DiskLens. For `hiberfil.sys`, disable hibernation through Windows `powercfg -h off` in an elevated prompt. |

<a id="en-shortcuts"></a>
### Shortcuts & Configuration

| Shortcut | Scope | Action |
| :--- | :--- | :--- |
| `Ctrl + 1` | In-App | Switch to **Smart Advisor** tab |
| `Ctrl + 2` | In-App | Switch to **Disk Explorer** tab |
| `Ctrl + 3` | In-App | Switch to **Cleanup History** tab |
| `F5` | In-App | Refresh drives, active directory scan, and Smart Advisor |
| `Alt + Up` | Disk Explorer | Navigate up to parent directory |
| `Escape` | Modals | Close open Explainer or Cleanup confirmation dialog |

Cleanup logs are stored beside `DiskLens.exe` in `cleanup_history.json` (falling back to the working directory when running via `cargo run`).

<a id="en-architecture"></a>
### Architecture & Performance

```text
src/
├── main.rs          # NativeOptions, embedded disklens.png window icon, eframe startup
├── app.rs           # DiskLensApp state, background worker threads (mpsc), keyboard shortcuts
├── scanner.rs       # Win32 drive APIs, rayon + walkdir parallel scanner, cancel token, Explorer opener
├── advisor.rs       # 3-zone recommendation rules (Safe / Review / Protected) + testable AdvisorEnv
├── cleaner.rs       # Hard-coded Red-Zone security barrier, trash Recycle Bin & permanent delete, SHEmptyRecycleBinW
├── explainer.rs     # 15-entry directory knowledge base + 5 heuristic path analyzers
├── history.rs       # cleanup_history.json reader/writer (schema-compatible with v1 logs)
├── tests.rs         # End-to-end parity tests ported from test_suite.py
└── ui/
    ├── mod.rs       # Dark palette tokens, button/card/bar helpers, path truncation
    ├── top_bar.rs   # Navigation tabs, drive chips, custom folder picker, refresh
    ├── drive_bar.rs # Selected drive capacity metrics, health pill, live scan progress & cancel
    ├── advisor.rs   # Safety zone tabs, selectable cards, path chips, sticky cleanup bar
    ├── explorer.rs  # Breadcrumbs, search filter, largest-first rows with relative size bars
    ├── history.rs   # All-time totals, expandable cleanup sessions, history reset confirmation
    └── modals.rs    # Safe cleanup confirmation/progress modal and Folder Explainer modal
```

Key design choices:
1. **Non-Blocking Background Workers ([src/app.rs](src/app.rs)):** Directory scans, Smart Advisor sizing, cleanup jobs, and Recycle Bin emptying execute on dedicated `std::thread` workers communicating via `mpsc` channels. Generation IDs discard stale responses when switching folders quickly, and repaint polling runs only while work is active.
2. **Junction & Reparse-Point Safety ([src/scanner.rs](src/scanner.rs), [src/cleaner.rs](src/cleaner.rs)):** Checks both `is_symlink()` and Windows `FILE_ATTRIBUTE_REPARSE_POINT` on directories so NTFS junctions never trigger infinite loops, inflated size totals, or accidental cross-drive deletions.
3. **Unconditional Red-Zone Guard ([src/cleaner.rs](src/cleaner.rs)):** `is_path_safe_to_delete` lexically normalizes `/`, `\`, `\\?\`, and `..` traversal components and blocks drive roots, `C:\Windows` (except `Temp` and `SoftwareDistribution\Download`), `Program Files`, `Users`, `USERPROFILE`, `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`, `System Volume Information`, and `$Recycle.Bin` before any filesystem call runs.
4. **Compact Release Profile ([Cargo.toml](Cargo.toml)):** Configured with `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`, and `windows_subsystem = "windows"`, producing a **3.33 MB** single binary with 19 passing automated tests (`cargo test`).

<a id="en-faq"></a>
### FAQ

**Does DiskLens require Python, Node.js, or a web browser?**
No. Starting with v2.0, DiskLens is a standalone native Rust executable (`DiskLens.exe`, 3.33 MB) rendered directly with `egui` / `eframe`.

**Will DiskLens delete my bookmarks, saved passwords, or Windows system files?**
No. Browser cache rules target only `Cache`, `Code Cache`, `GPUCache`, and `Media Cache` subdirectories. System paths in the Red Zone are hard-blocked inside the deletion engine itself.

**Does DiskLens send telemetry or require internet access?**
No. All scanning, analysis, explanations, cleanup, and history persistence run 100% offline on your machine.

**Can I still access the previous Python FastAPI + React version?**
Yes. The original codebase is preserved in the local Git branch `backup/python-react`.

---

<a id="bahasa-indonesia"></a>
## Bahasa Indonesia

**[Fitur Utama](#id-fitur) · [Tutorial](#id-tutorial) · [Shortcut](#id-shortcut) · [Arsitektur](#id-arsitektur) · [FAQ](#id-faq)**

<a id="id-fitur"></a>
### Fitur Utama

| Kategori | Detail Teknis |
| :--- | :--- |
| **Monitor Kapasitas Drive** | Mendeteksi seluruh drive Windows melalui Win32 `GetLogicalDrives`, `GetDriveTypeW`, `GetDiskFreeSpaceExW`, dan `GetVolumeInformationW`, menampilkan label volume, jenis filesystem, bar kapasitas terpakai/kosong, serta indikator status ruang (`<25%` rendah, `<10%` kritis). |
| **Disk Explorer Multi-Thread** | Pemindai hierarki folder paralel menggunakan `rayon` dan `walkdir` pada background thread dengan channel `mpsc`. Menampilkan progres jumlah file/folder/kapasitas secara langsung, mendukung tombol **Cancel Scan**, melewati junction/reparse-point NTFS agar tidak looping atau terhitung ganda, mengurutkan item terbesar di atas, serta mendukung pemilihan folder kustom lewat dialog native (`rfd`). |
| **Smart Cleanup Advisor (3 Zona Keamanan)** | Mengklasifikasikan cache dan sisa file ke **Zona Hijau (Safe to Delete)**: `%TEMP%`, cache Chrome/Edge/Brave, cache NPM/Pip, Windows Update & Delivery Optimization, shader cache GPU; **Zona Kuning (Review Needed)**: profil Chrome `.old`/`.corrupted`, cache render/proxy CapCut, cache offline Spotify, installer di Downloads berumur >30 hari; dan **Zona Merah (System Protected)**: `C:\Windows`, `pagefile.sys`, `hiberfil.sys`, dan `System Volume Information`. |
| **Folder Explainer** | Basis pengetahuan bawaan (15 direktori Windows, browser, GPU, dan developer) ditambah 5 aturan heuristik (`cache`/`temp`, `.old`/`.corrupted`, `node_modules`/`target`/`dist`, subdirektori sistem Windows) untuk menjelaskan pemilik folder, fungsi, dan dampak jika dihapus. |
| **One-Click Safe Cleaner** | Memeriksa proteksi Zona Merah di dalam `delete_target_path` sebelum menyentuh filesystem. Default memindahkan file ke Windows Recycle Bin (`trash`), menyediakan opsi Hapus Permanen dengan kotak centang konfirmasi eksplisit, menjaga folder induk `%TEMP%`, melewati file yang sedang dikunci aplikasi secara aman, serta mendukung pengosongan Recycle Bin melalui `SHEmptyRecycleBinW`. |
| **Riwayat Pembersihan Persisten** | Membaca dan menulis `cleanup_history.json` (kompatibel penuh dengan format log DiskLens v1), mencatat total ruang pulih sepanjang waktu, jumlah sesi, jumlah file terhapus, metode hapus, serta rincian per path hingga 100 sesi terbaru. |

<a id="id-tutorial"></a>
### Tutorial & Penggunaan

#### 1. Instalasi

**Opsi A: Binary Siap Pakai (Disarankan)**
1. Unduh `DiskLens.exe` dari halaman [Releases](../../releases) (atau gunakan `DiskLens.exe` hasil kompilasi di direktori utama proyek).
2. Klik dua kali `DiskLens.exe` untuk langsung menjalankan aplikasi tanpa instalasi Python atau Node.js.

**Opsi B: Build dari Source**
Membutuhkan toolchain Rust 1.85+ (Edition 2024) di Windows:

```powershell
git clone https://github.com/Asharuu/DiskLens.git
cd DiskLens
cargo test
cargo build --release
```

File executable rilis tersimpan di `target\release\DiskLens.exe` (dengan ikon `disklens.ico` otomatis tertanam jika `llvm-windres` atau `windres` tersedia di `PATH`).

#### 2. Skenario Dasar: Pembersihan Aman via Smart Advisor
1. Jalankan `DiskLens.exe`. Aplikasi langsung membaca kapasitas drive dan memindai cache sistem di background.
2. Pada tab **Smart Advisor**, tinjau daftar item di **Green: Safe to Delete** (tercentang otomatis).
3. Klik **Explain** pada path mana pun untuk melihat pemilik dan dampak penghapusan, atau **Explorer** untuk membukanya di Windows File Explorer.
4. Klik **Clean Selected...** di bar bawah.
5. Pada modal konfirmasi, gunakan **Move to Windows Recycle Bin** (default, dapat dipulihkan) atau pilih **Permanent Delete** lalu centang kotak konfirmasi.
6. Klik tombol konfirmasi untuk menjalankan pembersihan, lalu klik **Done & Refresh** setelah laporan selesai tampil.

#### 3. Skenario Lanjutan: Memeriksa Folder Kustom di Disk Explorer
1. Klik **Pick Folder...** di bar atas (atau pindah ke tab **Disk Explorer** lewat `Ctrl + 2`).
2. Pilih folder mana pun di komputer. Pemindaian berjalan paralel di thread terpisah sambil menampilkan progres jumlah file dan kapasitas terindeks.
3. Klik **Cancel Scan** kapan saja untuk menghentikan pemindaian panjang dan melihat hasil parsial.
4. Gunakan kotak pencarian untuk memfilter nama file/folder, klik nama folder untuk masuk ke dalamnya, klik **`?`** untuk menjalankan Folder Explainer, atau klik **Clean** pada item non-sistem.

#### 4. Failsafe & Penanganan Masalah

| Gejala | Penyebab Umum | Solusi |
| :--- | :--- | :--- |
| **Kapasitas disk fisik belum bertambah setelah pembersihan** | File dipindahkan ke Windows Recycle Bin. | Klik **Empty Recycle Bin Now** pada dialog hasil atau tombol **Empty Recycle Bin** di tab **Cleanup History**. |
| **Sebagian file cache browser dilewati (skipped)** | Chrome, Edge, atau Brave masih aktif dan mengunci file cache. | Tutup semua jendela browser (termasuk proses background), tekan `F5`, lalu ulangi pembersihan. |
| **Tombol hapus bertuliskan `Locked` atau status `blocked`** | Path termasuk Zona Merah yang diproteksi (`C:\Windows`, root drive, `pagefile.sys`, `hiberfil.sys`, `System Volume Information`, root profil user). | Proteksi ini bersifat permanen di mesin pembersih. Untuk `hiberfil.sys`, nonaktifkan hibernasi lewat `powercfg -h off` di Command Prompt Administrator. |

<a id="id-shortcut"></a>
### Shortcut & Konfigurasi

| Shortcut | Cakupan | Aksi |
| :--- | :--- | :--- |
| `Ctrl + 1` | Dalam Aplikasi | Pindah ke tab **Smart Advisor** |
| `Ctrl + 2` | Dalam Aplikasi | Pindah ke tab **Disk Explorer** |
| `Ctrl + 3` | Dalam Aplikasi | Pindah ke tab **Cleanup History** |
| `F5` | Dalam Aplikasi | Muat ulang drive, pemindaian folder aktif, dan Smart Advisor |
| `Alt + Up` | Disk Explorer | Naik ke direktori induk (parent) |
| `Escape` | Modal | Menutup jendela Folder Explainer atau konfirmasi pembersihan |

Log riwayat disimpan di samping `DiskLens.exe` pada file `cleanup_history.json` (atau di direktori kerja saat dijalankan lewat `cargo run`).

<a id="id-arsitektur"></a>
### Arsitektur & Performa

```text
src/
├── main.rs          # Konfigurasi NativeOptions, ikon jendela disklens.png, startup eframe
├── app.rs           # State DiskLensApp, orkestrasi background thread (mpsc), shortcut keyboard
├── scanner.rs       # API drive Win32, pemindai paralel rayon + walkdir, cancel token, buka Explorer
├── advisor.rs       # Aturan rekomendasi 3 zona (Safe / Review / Protected) + AdvisorEnv untuk test
├── cleaner.rs       # Proteksi Zona Merah, hapus ke Recycle Bin (trash) & permanen, SHEmptyRecycleBinW
├── explainer.rs     # Basis pengetahuan 15 direktori + 5 aturan heuristik analisis path
├── history.rs       # Persistensi cleanup_history.json (kompatibel penuh dengan log v1)
├── tests.rs         # Suite pengujian end-to-end hasil porting test_suite.py
└── ui/
    ├── mod.rs       # Token tema gelap, helper tombol/kartu/bar, pemendek path
    ├── top_bar.rs   # Tab navigasi, pemilih drive, pemilih folder kustom, refresh
    ├── drive_bar.rs # Ringkasan kapasitas drive, indikator kesehatan, progres scan & cancel
    ├── advisor.rs   # Tab zona keamanan, kartu rekomendasi, chip path, bar aksi bawah
    ├── explorer.rs  # Breadcrumb, filter pencarian, daftar terbesar-dulu dengan bar proporsional
    ├── history.rs   # Total akumulatif, daftar sesi yang dapat diperluas, konfirmasi hapus riwayat
    └── modals.rs    # Modal konfirmasi & progres pembersihan serta modal Folder Explainer
```

Keputusan teknis utama:
1. **Background Worker Non-Blocking ([src/app.rs](src/app.rs)):** Pemindaian folder, kalkulasi Smart Advisor, proses pembersihan, dan pengosongan Recycle Bin berjalan di `std::thread` terpisah melalui channel `mpsc`. ID generasi mencegah hasil scan lama menimpa folder baru, dan repaint periodik hanya aktif saat pekerjaan berjalan.
2. **Keamanan Junction & Reparse Point ([src/scanner.rs](src/scanner.rs), [src/cleaner.rs](src/cleaner.rs)):** Memeriksa `is_symlink()` dan atribut Windows `FILE_ATTRIBUTE_REPARSE_POINT` pada direktori agar junction NTFS tidak memicu rekursi tak berujung, ukuran ganda, atau penghapusan lintas drive.
3. **Penghalang Zona Merah Tanpa Pengecualian ([src/cleaner.rs](src/cleaner.rs)):** `is_path_safe_to_delete` menormalisasi `/`, `\`, `\\?\`, dan traversal `..` lalu memblokir root drive, `C:\Windows` (kecuali `Temp` dan `SoftwareDistribution\Download`), `Program Files`, `Users`, `USERPROFILE`, `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`, `System Volume Information`, serta `$Recycle.Bin` sebelum operasi filesystem apa pun dijalankan.
4. **Profil Rilis Ringkas ([Cargo.toml](Cargo.toml)):** Menggunakan `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`, dan `windows_subsystem = "windows"`, menghasilkan binary tunggal **3.33 MB** dengan 19 unit & integration test lulus (`cargo test`).

<a id="id-faq"></a>
### FAQ

**Apakah DiskLens membutuhkan Python, Node.js, atau browser?**
Tidak. Mulai v2.0, DiskLens adalah aplikasi desktop native Rust tunggal (`DiskLens.exe`, 3.33 MB) berbasis `egui` / `eframe`.

**Apakah bookmark browser, password tersimpan, atau file sistem Windows bisa ikut terhapus?**
Tidak. Aturan cache browser hanya menyasar subfolder `Cache`, `Code Cache`, `GPUCache`, dan `Media Cache`. Seluruh jalur sistem Zona Merah diblokir langsung di level mesin pembersih.

**Apakah DiskLens memerlukan koneksi internet atau mengirim telemetri?**
Tidak. Seluruh pemindaian, analisis, penjelasan direktori, pembersihan, dan penyimpanan riwayat berjalan 100% lokal secara offline.

**Apakah versi Python FastAPI + React sebelumnya masih bisa diakses?**
Ya. Seluruh kode versi sebelumnya tersimpan utuh pada branch Git lokal `backup/python-react`.

---

<p align="center"><em>“See what fills your drive, understand what it does, and clean only what is safe.”</em></p>

## License

MIT — see [LICENSE](LICENSE).
