# Lisensi dan Atribusi Pihak Ketiga

Hai👋

Di bawah ini daftar lisensi paket yang saya pakai di OsuLink Bridge. Teks lisensi lengkapnya bisa kamu buka di [licenses.html](licenses.html), dan data mentahnya ada di `src/assets/doc/license.json`.

## Software dan Build Tools

### Runtime

- **tauri 2.12.7** — Apache License 2.0 OR MIT; Tauri Programme within The Commons Conservancy; 2017–2026. [Sumber](https://github.com/tauri-apps/tauri)
- **tauri-plugin-autostart 2.7.0** — Apache License 2.0 OR MIT; Tauri Programme within The Commons Conservancy; 2017–2026. [Sumber](https://github.com/tauri-apps/plugins-workspace)
- **tauri-plugin-notification 2.8.1** — Apache License 2.0 OR MIT; Tauri Programme within The Commons Conservancy; 2017–2026. [Sumber](https://github.com/tauri-apps/plugins-workspace)
- **tauri-plugin-single-instance 2.5.5** — Apache License 2.0 OR MIT; Tauri Programme within The Commons Conservancy; 2017–2026. [Sumber](https://github.com/tauri-apps/plugins-workspace)
- **axum 0.8.9** — MIT License; Axum Contributors; 2019–2026. [Sumber](https://github.com/tokio-rs/axum)
- **tokio 1.54.1** — MIT License; Tokio Contributors; 2016–2026. [Sumber](https://github.com/tokio-rs/tokio)
- **serde 1.0.229** — Apache License 2.0 OR MIT; Erick Tryzelaar, David Tolnay and contributors; 2012–2026. [Sumber](https://github.com/serde-rs/serde)
- **serde_json 1.0.154** — Apache License 2.0 OR MIT; Serde Developers; 2014–2026. [Sumber](https://github.com/serde-rs/json)
- **chrono 0.4.45** — Apache License 2.0 OR MIT; Kang Seonghoon and Chrono contributors; 2014–2026. [Sumber](https://github.com/chronotope/chrono)
- **sha2 0.10.9** — Apache License 2.0 OR MIT; RustCrypto Developers; 2015–2026. [Sumber](https://github.com/RustCrypto/hashes)
- **ureq 3.4.2** — Apache License 2.0 OR MIT; Martin Algesten, Jacob Hoffman-Andrews and contributors; 2018–2026. [Sumber](https://github.com/algesten/ureq)
- **local-ip-address 0.6.13** — Apache License 2.0 OR MIT; Leo Borai; 2021–2026. [Sumber](https://github.com/LeoBorai/local-ip-address)
- **rcgen 0.13.2** — Apache License 2.0 OR MIT; est31 and rcgen contributors; 2019–2026. [Sumber](https://github.com/rustls/rcgen)
- **rustls 0.23.46** — Apache License 2.0 OR ISC OR MIT; Joseph Birr-Pixton and rustls contributors; 2016–2026. [Sumber](https://github.com/rustls/rustls)
- **tokio-rustls 0.26.6** — Apache License 2.0 OR MIT; Rustls Contributors; 2017–2026. [Sumber](https://github.com/rustls/tokio-rustls)

### Build Tools

- **tauri-build 2.7.6** — Apache License 2.0 OR MIT; Tauri Programme within The Commons Conservancy; 2017–2026. [Sumber](https://github.com/tauri-apps/tauri)
- **@tauri-apps/cli 2.12.6** — Apache License 2.0 OR MIT; Tauri Programme within The Commons Conservancy; 2017–2026. [Sumber](https://github.com/tauri-apps/tauri)

## Proyek

- **OsuLink Bridge 0.0.1** — GNU Affero General Public License v3.0; Zhyllan Fyllah (Jirankun); 2026. [Teks lisensi](LICENSE.md)

## Catatan kecil

- Lisensi pihak ketiga yang dipakai di sini: Apache License 2.0, MIT License, dan ISC License.
- Yang saya rinci cuma dependensi langsung di `src-tauri/Cargo.toml` dan `package.json`. Dependensi transitif ikut lisensi paket induknya, jadi tidak saya tulis satu per satu biar halamannya tidak penuh.
- `tauri-build` dan `@tauri-apps/cli` cuma dipakai saat build, bukan saat aplikasi jalan.

Kalau kamu mau fork, modifikasi, atau pakai ulang proyek ini, jangan lupa ikuti lisensi masing-masing paketnya ya. Kalau ada lisensi yang terlewat atau ada pertanyaan soal atribusi, kabari saya. Salam dev dari Indonesia 🇮🇩
