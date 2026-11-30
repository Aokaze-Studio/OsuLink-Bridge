## OsuLink Bridge {{VERSION}}

Bridge desktop untuk OsuLink di Android: menerima permintaan unduhan beatmap dari
HP, mengunduhnya, lalu mengimpornya ke osu!lazer.

- **Linux** — unduh `OsuLink Bridge_{{VERSION}}_amd64.AppImage`, lalu
  `chmod +x` dan jalankan. Butuh `webkit2gtk-4.1`; ikon tray butuh
  `libayatana-appindicator` (GNOME 40+ perlu ekstensi *AppIndicator Support*).
- **Windows** — unduh `OsuLink Bridge_{{VERSION}}_x64-setup.exe`. Installer
  per-user, tidak butuh admin; aplikasi duduk di notification area.
- **macOS** — unduh `OsuLink Bridge_{{VERSION}}_x64.dmg`.

Autostart: Linux memakai entri XDG `~/.config/autostart/net.aokaze.osulink.bridge.desktop`,
Windows memakai `HKCU\...\Run`. Kalau AppImage dipindah, nyalakan ulang sakelar
autostart di pengaturan Bridge.

Build otomatis dari commit `{{SHA}}` (tag `{{TAG}}`).
