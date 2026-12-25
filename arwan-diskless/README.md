# Arwan Diskless — Native Rust Windows Diskless Server Suite

**Arwan Diskless** adalah suite diskless SAN-boot Windows native yang ditulis sepenuhnya dalam **Rust** (tanpa web server, tanpa frontend web/Tauri, tanpa backend WDS/iSCSI Target Server Windows, dan tanpa custom kernel driver `.sys`). Lisensi: **Apache-2.0** (OSI-approved).

## 1. Arsitektur Workspace Cargo

| Crate | Binary Output | Peran |
| :--- | :--- | :--- |
| `crates/shared-lib` | Library `arwan-shared` | Skema `config.toml`, model Client/Image/Driver, protokol IPC lokal terautentikasi token |
| `crates/server` | `arwan-diskless-service.exe` | Windows Service 24/7 (control plane + data plane): DHCP/ProxyDHCP (UDP 67), TFTP `blksize`+`windowsize` (UDP 69), HTTP/iPXE boot payload (TCP 8080), Pure-Rust RFC 7143 multi-LUN iSCSI Target (TCP 3260), Dual-layer volatile Write-Back (RAM + SSD scratch), Master Image Read Cache, Client Registry, IPC Server |
| `crates/console` | `arwan-diskless-console.exe` | Companion GUI desktop `egui`/`eframe` pure Rust (font >= 15px, kontras tinggi). Dapat dibuka/tutup kapan saja tanpa menghentikan Windows Service |
| `crates/image-tool` | `arwan-image-tool.exe` | Aplikasi desktop/CLI Master Image Upload Tool: `dism.exe` capture/mount/add-driver/validate, pemisahan NIC (boot-critical) vs GPU (profile-only), generator WinPE `iscsicli`, dan publisher ke server via IPC |

## 2. Keputusan Arsitektur Mengikat

1. **Semua layanan jaringan pure Rust**: Tidak memakai Windows DHCP Server role, WDS, atau Microsoft iSCSI Target Server.
2. **Tanpa custom kernel driver `.sys`**: Client mengakses storage via **Windows native iSCSI Initiator** (`msiscsi` + `iscsicli`). Ini menghilangkan kebutuhan sertifikat EV kernel signing dan menjaga kompatibilitas penuh dengan HVCI.
3. **Write-back volatil per client**: Setiap client memakai 128 MB RAM L1 cache + scratch file pada 1 SSD fisik khusus write-back (`E:\ArwanWriteback`). Setiap kali client reboot (`DHCPDISCOVER`) atau sesi iSCSI putus, seluruh delta dibuang permanen.
4. **Windows Service 24/7 + Console terpisah**: `arwan-diskless-service.exe` berjalan sebagai auto-start Windows Service dengan failure recovery restart otomatis. Tombol Start/Stop/Restart di console hanya mengontrol komponen individu (DHCP, TFTP, HTTP, iSCSI).
5. **Kompatibilitas Windows 11 + Riot Vanguard**: Master image mempertahankan UEFI, Secure Boot = On, TPM 2.0 = Present/Ready, HVCI = Running, dan `vgk.sys` utuh. Tidak ada bypass TPM/Secure Boot dalam bentuk apa pun. Validasi di client memakai `scripts/verify-vanguard-integrity.ps1`.
6. **Manajemen Driver NIC vs GPU**:
   - **NIC (Boot-Critical)**: Wajib ada di repository lokal tervalidasi (`.inf` + `.cat` + `.sys` resmi vendor), di-inject ke `boot.wim` (WinPE) dan offline OS via `dism.exe /Add-Driver /Recurse`.
   - **GPU (Non-Boot-Critical)**: Di-inject berdasarkan hardware profile ke offline OS (bukan ke `boot.wim`), wajib untuk akselerasi GPU Valorant. Tidak pernah mengunduh driver otomatis saat boot.

## 3. Target 30 Detik: Analisis Fisika Jujur (Desain Bersyarat, Bukan Janji)

Target **60 client cold-boot serentak dalam ~30 detik** secara fisik bergantung pada kapasitas jaringan dan storage, bukan sekadar kode server:

- Asumsi payload boot Windows 11 bersih per client: `~320 MB` WinPE `boot.wim` via HTTP + `~1.3 GB` baca OS blok iSCSI hingga desktop siap = **`~1.62 GB` per client**.
- Untuk **60 client serentak**: total trafik baca = **`~97.2 GB` (~778 Gbit)**.
- **Pada uplink server 10 Gbps** (~9.2 Gbps efektif / ~1.15 GB/s): batas bawah fisika murni = `97.2 / 1.15 ≈ 84.5 detik` (di luar waktu POST/UEFI). **Mustahil mencapai 30 detik pada uplink 10 Gbps** — ini adalah bottleneck kawat, bukan bug software.
- **Agar fisik mampu mendekati 30 detik untuk 60 client**:
  - Uplink server **40 Gbps (QSFP+) atau 100 Gbps** (minimal 25 Gbps untuk image ramping), switch **non-blocking**, client port 1 Gbps.
  - **Master RAM Read Cache 32–64 GB** di server sehingga 60 client membaca blok OS panas dari DRAM (>40 GB/s), bukan NVMe random IOPS.
  - **NVMe Gen4** untuk master image + **1 NVMe/SSD fisik terpisah khusus write-back** agar write tidak mengganggu read.
  - Jalankan `scripts/benchmark-boot-storm.ps1` pada hardware nyata dan laporkan angka P50/P95/Max apa adanya.

## 4. Cara Build & Packaging MSI (Windows x64)

Prasyarat di mesin build Windows 11 / Server 2022:
- Rust stable (`rustup target add x86_64-pc-windows-msvc`)
- WiX Toolset v3 (`candle.exe` & `light.exe` di PATH) atau `cargo-wix`

```powershell
.\scripts\build.ps1
```

Output: `dist\arwan-diskless-server.msi` yang meng-install `arwan-diskless-service.exe` (auto-start service), `arwan-diskless-console.exe`, `arwan-image-tool.exe`, dan default `C:\ProgramData\ArwanDiskless\config.toml`.

## 5. Kebijakan Code Signing (SignPath Foundation)

- Proyek berlisensi **Apache-2.0**, 100% open-source tanpa komponen proprietary.
- Workflow `.github/workflows/release-signpath.yml` mengirim binary first-party (`arwan-diskless-service.exe`, `arwan-diskless-console.exe`, `arwan-image-tool.exe`, `arwan-diskless-server.msi`) ke **SignPath Foundation** untuk penandatanganan gratis otomatis pada tag rilis `v*`.
- **Catatan penting**: Driver vendor (Intel/Realtek NIC, NVIDIA/AMD GPU) adalah binary pihak ketiga yang dikelola lokal oleh admin; Arwan tidak mendistribusikan ulang maupun menandatangani driver vendor (mereka tetap memakai tanda tangan resmi WHQL/vendor masing-masing).

## 6. Batasan Jujur & Rencana Validasi Hardware Nyata

Kode workspace Rust ini dirancang agar langsung dapat dikompilasi di Windows (`x86_64-pc-windows-msvc`), namun beberapa pengujian wajib dilakukan pada perangkat keras fisik Windows nyata:
1. **Interoperabilitas Windows iSCSI Initiator + WinPE**: Menguji negosiasi PDU RFC 7143 (`crates/server/src/iscsi.rs`) termasuk multi-PDU Data-Out untuk write > `FirstBurstLength` dan CHAP opsional pada Windows 11 24H2 iSCSI Initiator nyata (atau mengaktifkan backend `iscsi-crate` bila diperlukan di iterasi berikutnya).
2. **Validasi Riot Vanguard Live**: Menjalankan `scripts/verify-vanguard-integrity.ps1` dan meluncurkan Valorant dari diskless LUN 0 + LUN 1 untuk memastikan `vgk.sys` menerima rantai UEFI Secure Boot + TPM 2.0 + HVCI pada motherboard client target.
3. **Benchmark 60-Client Boot Storm**: Menjalankan `scripts/benchmark-boot-storm.ps1` pada switch non-blocking nyata (10G vs 25G/40G) dan mempublikasikan laporan angka aktual.
