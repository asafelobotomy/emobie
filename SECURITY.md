# Security Policy

## Reporting a vulnerability

Please do not open a public issue for security problems. Use GitHub's private vulnerability reporting (Security tab, "Report a vulnerability") or contact the maintainer directly.

You can expect an acknowledgement within a few days.

## Known dependency advisories

- **glib 0.18 (GHSA-wrw7-89jp-8q8g / RUSTSEC-2024-0429, medium).** `glib::VariantStrIter` is
  unsound in glib before 0.20. emobie gets glib 0.18 through Tauri's GTK 3 stack (`gtk` 0.18,
  the last gtk3-rs release, which pins it), so there is no version to move to until Tauri
  leaves GTK 3. Neither emobie nor any crate in its dependency tree uses `VariantStrIter` or
  `Variant::array_iter_str` (checked 2026-12-04 by searching every crate in `Cargo.lock`), so
  the faulty code is never run. The Dependabot alert is dismissed as "vulnerable code is not
  used"; check again when Tauri's GTK stack changes.
