# Panduan Build & Self-Signed MSI Lokal — Arwan Diskless

Skrip ini memungkinkan Anda membangun, menandatangani secara digital (self-signed dengan timestamp DigiCert), memaketkan MSI via WiX Toolset v3, dan memverifikasi hasil akhir dalam **satu perintah otomatis** di server Windows 11 Anda tanpa interaksi manual.

---

## 1. Cara Menjalankan Build (1 Perintah)

Buka **PowerShell sebagai Administrator** (*Run as Administrator*), masuk ke folder repositori, lalu jalankan:

```powershell
.\build-release.ps1
```

*(Anda juga dapat menjalankannya langsung dari dalam folder `arwan-diskless\` dengan `.\arwan-diskless\build-release.ps1`.)*

Skrip akan menjalankan 7 tahap otomatis tanpa `Read-Host`:

1. **Checking prerequisites** (`scripts\ensure-tools.ps1`): mengecek dan meng-install otomatis jika belum ada:
   - Visual Studio 2022 C++ Build Tools (`link.exe`)
   - Rust Toolchain (`stable` + target `x86_64-pc-windows-msvc`)
   - WiX Toolset v3 (`candle.exe` + `light.exe` — mendeteksi `PATH`, `$env:WIX`, `C:\Program Files (x86)\WiX Toolset v3.11\bin\`, `v3.14`, atau mengunduh binary resmi v3.14.1)
   - Windows SDK Signing Tools (`signtool.exe`)
2. **Ensuring self-signed certificate** (`scripts\ensure-cert.ps1`): membuat/menggunakan ulang sertifikat `CN=Arwan Diskless Dev (TEST ONLY)` di `C:\ArwanBuild\signing\arwan-test.pfx` dengan password acak di `C:\ArwanBuild\signing\password.txt`, lalu memasang `.cer` ke `LocalMachine\Root` dan `LocalMachine\TrustedPublisher`.
3. **Building Rust workspace (release)**: menjalankan `cargo build --release --workspace --target x86_64-pc-windows-msvc`.
4. **Signing EXE files**: menandatangani `arwan-diskless-service.exe`, `arwan-diskless-console.exe`, dan `arwan-image-tool.exe` dengan `signtool.exe` + `/tr http://timestamp.digicert.com /td sha256 /fd sha256`.
5. **Building MSI via WiX**: memaketkan `wix\main.wxs` menggunakan `candle.exe` + `light.exe` ke `C:\ArwanBuild\output\arwan-diskless-server.msi`.
6. **Signing MSI**: menandatangani `arwan-diskless-server.msi` dengan SHA-256 + timestamp DigiCert.
7. **Verifying signature**: menjalankan `Get-AuthenticodeSignature` dan memastikan status tepat `Valid` (gagal keras bila status selain `Valid`).

### Idempotensi & Log

- **Aman dijalankan berkali-kali**: tool yang sudah ada dilewati, sertifikat yang masih berlaku dipakai ulang tanpa duplikasi di Certificate Store, dan MSI output ditimpa bersih.
- **Log lengkap**: `C:\ArwanBuild\build.log`
- **State resume**: `C:\ArwanBuild\state.json`
- **Output tunggal**: `C:\ArwanBuild\output\arwan-diskless-server.msi`

---

## 2. Cara Install di Server (Langkah Terpisah)

`build-release.ps1` **tidak** langsung meng-install MSI. Setelah build sukses, jalankan di PowerShell Administrator:

```powershell
.\arwan-diskless\install-server.ps1
```

Skrip ini akan:
- Meng-install MSI secara silent (`msiexec /i ... /qn /norestart`) dengan log ke `C:\ArwanBuild\install.log`.
- Memverifikasi service `ArwanDisklessService` berstatus **Running** dan startup **Automatic**.
- Menampilkan lokasi instalasi (`C:\Program Files\ArwanDiskless\bin`), konfigurasi (`C:\ProgramData\ArwanDiskless\config.toml`), serta cara membuka `arwan-diskless-console.exe`.

---

## 3. Catatan Jujur: Hal yang Tidak Bisa Diotomatiskan Sepenuhnya

1. **Reboot 1x setelah instalasi pertama Build Tools / Windows SDK (Windows 11 bersih)**
   - Installer Visual Studio C++ Build Tools atau Windows SDK terkadang mengembalikan kode `3010` / `1641` (butuh restart agar komponen & `PATH` aktif penuh).
   - Skrip menangani ini secara otomatis: progress disimpan ke `C:\ArwanBuild\state.json` lalu berhenti bersih dengan pesan *"Reboot diperlukan. Setelah reboot, jalankan ulang .\build-release.ps1 — skrip akan lanjut dari langkah terakhir."*
   - **Langkah manual Anda:** restart Windows sekali, lalu jalankan ulang `.\build-release.ps1`.
2. **Hak Administrator (UAC)**
   - Pemasangan Visual Studio Build Tools, Windows SDK, import sertifikat ke `LocalMachine\Root`, dan instalasi Windows Service wajib dijalankan dari terminal **PowerShell Administrator**.
   - Jika ExecutionPolicy PowerShell memblokir skrip lokal pada Windows 11 baru, jalankan sekali di PowerShell Administrator:
     ```powershell
     Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass
     .\build-release.ps1
     ```
3. **Koneksi Internet**
   - Dibutuhkan saat mengunduh prasyarat (Build Tools, Rust, WiX v3, Windows SDK) dan saat menghubungi server timestamp RFC 3161 DigiCert (`http://timestamp.digicert.com`).
4. **Batas Pemakaian Sertifikat Self-Signed**
   - Sertifikat `CN=Arwan Diskless Dev (TEST ONLY)` **hanya dipercaya di mesin tempat `arwan-test.cer` dipasang ke `LocalMachine\Root`**.
   - **Jangan distribusikan MSI self-signed ini ke warnet/komputer pihak lain** karena akan memicu peringatan Windows SmartScreen / Unknown Publisher. Untuk distribusi publik, gunakan jalur **SignPath Foundation** di GitHub Actions atau sertifikat OV Code Signing.
5. **Verifikasi Lokal pada Lingkungan Build**
   - Skrip PowerShell ini ditulis untuk Windows 11 (kompatibel dengan Windows PowerShell 5.1 dan PowerShell 7+) dan perlu dieksekusi pertama kali pada mesin Windows 11 target Anda karena lingkungan pengembangan AI Studio berjalan di Linux.
