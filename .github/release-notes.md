## OsuLink Bridge {{VERSION}}

Hai👋 Ini rilis OsuLink Bridge versi {{VERSION}}.

Bridge desktop pendamping OsuLink di Android: penerima permintaan unduhan beatmap dari mobile, mengunduhnya, dan mengimpornya ke osu!lazer.

- **Linux** — unduh `OsuLink Bridge_{{VERSION}}_amd64.AppImage`, kemudian `chmod +x` dan jalankan. Mungkin butuh `webkit2gtk-4.1`; ikon tray juga butuh `libayatana-appindicator` (GNOME 40+ perlu ekstensi *AppIndicator Support*).
- **Windows** — unduh `OsuLink Bridge_{{VERSION}}_x64-setup.exe`. Installer per-user, tidak perlu menjalankan dengan hak  admin; aplikasi akan berjalan dan tampil di area notifikasi.

Autostart: Linux memakai entri XDG `~/.config/autostart/net.aokaze.osulink.bridge.desktop`, Windows memakai `HKCU\...\Run`. Kalau AppImage dipindah, nyalakan ulang autostart di pengaturan Bridge.

Dibangun dari commit `{{SHA}}` (tag `{{TAG}}`).
