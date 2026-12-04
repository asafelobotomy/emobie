#!/usr/bin/env bash
# Checks on the input helper's unit and udev rules, and that the Arch package installs them.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# The PKGBUILD installs every file the helper and Grant need.
for f in \
  usr/bin/emobie-inputd \
  usr/lib/systemd/user/emobie-inputd.service \
  usr/share/emobie/setup-input-access.sh \
  usr/share/emobie/99-emobie-input.rules \
  usr/share/emobie/98-emobie-keyboard-read.rules \
  usr/share/polkit-1/actions/io.github.asafelobotomy.emobie.inputd.policy \
  usr/bin/emobie-provider \
  usr/share/emobie/emoji.json; do
  if ! grep -qF "\$pkgdir/$f" "$ROOT/packaging/aur/emobie/PKGBUILD"; then
    echo "packaging/aur/emobie/PKGBUILD does not install /$f" >&2
    exit 1
  fi
done

# Every copy of the hardened unit must tolerate a missing state directory,
# otherwise systemd fails the unit with 226/NAMESPACE on a fresh account.
for f in \
  "$ROOT/packaging/systemd/emobie-inputd.service" \
  "$ROOT/packaging/install-inputd-user.sh"; do
  if grep -q 'ReadWritePaths=%h' "$f"; then
    echo "$f: ReadWritePaths must be prefixed with '-' (missing dir => 226/NAMESPACE)" >&2
    exit 1
  fi
done

# The shipped udev rule must not grant keyboard *read* access (event nodes).
if grep -Ev '^[[:space:]]*(#|$)' "$ROOT/packaging/udev/99-emobie-input.rules" | grep -q 'event\*'; then
  echo "packaging/udev/99-emobie-input.rules grants keyboard event access" >&2
  exit 1
fi

# Opt-in keyboard read is ACL-only: GROUP=/MODE= on event nodes would take
# them away from the `input` group other tools rely on.
if grep -Ev '^[[:space:]]*(#|$)' "$ROOT/packaging/udev/98-emobie-keyboard-read.rules" | grep -qE 'GROUP=|MODE='; then
  echo "packaging/udev/98-emobie-keyboard-read.rules must use ACLs, not GROUP=/MODE=" >&2
  exit 1
fi

echo "inputd unit/udev/package checks OK"

