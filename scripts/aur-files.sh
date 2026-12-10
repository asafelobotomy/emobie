#!/bin/sh
# uq-aur 1.0.0
# Writes the AUR files for a release: aur/<pkgname>/ holds the PKGBUILD from DIR with pkgver,
# pkgrel=1 and the checksum of GitHub's archive of TAG filled in, its .SRCINFO, and any other file
# in DIR (an .install script). Run as root in an Arch container (the release workflow's `aur`
# job); the files are pushed to the AUR from the owner's machine. Vendored unchanged from uQ's
# native/uq-aur.
#
#   scripts/aur-files.sh v1.2.3 [DIR]
#
# REPO is $GITHUB_REPOSITORY, else the origin remote. DIR is the first of packaging/aur/<repo
# name in lower case>, dist/aur/<name> and packaging/aur that holds a PKGBUILD.
# AUR_FILES_DRY=1 only prints "repo dir name" (tests).
set -eu

tag=${1:?usage: scripts/aur-files.sh vX.Y.Z [DIR]}
repo=${GITHUB_REPOSITORY:-$(git config --get remote.origin.url 2>/dev/null |
    sed -E 's#^(git@[^:]+:|https?://[^/]+/)##; s#\.git$##')}
[ -n "$repo" ] || { echo "aur-files: no GITHUB_REPOSITORY and no origin remote" >&2; exit 1; }
lower=$(basename "$repo" | tr '[:upper:]' '[:lower:]')
dir=${2:-}
if [ -z "$dir" ]; then
    for d in "packaging/aur/$lower" "dist/aur/$lower" packaging/aur; do
        if [ -f "$d/PKGBUILD" ]; then dir=$d; break; fi
    done
fi
[ -n "$dir" ] && [ -f "$dir/PKGBUILD" ] || { echo "aur-files: no PKGBUILD in ${dir:-packaging/aur/$lower}" >&2; exit 1; }
name=$(basename "$dir")
if [ "${AUR_FILES_DRY:-}" = 1 ]; then echo "$repo $dir $name"; exit 0; fi

version=${tag#v}
case $version in
    *-*) echo "$tag is a pre-release: the AUR gets stable releases only"; exit 0 ;;
esac
case $version in
    *[!0-9.]* | '') echo "not a release tag: $tag" >&2; exit 1 ;;
esac

out=aur/$name
rm -rf "$out"
mkdir -p "$out"
cp -R "$dir"/. "$out"/

archive=$(mktemp)
trap 'rm -f "$archive"' EXIT
curl -fsSL --retry 3 -o "$archive" "https://github.com/$repo/archive/refs/tags/$tag.tar.gz"
sum=$(sha256sum "$archive" | cut -d' ' -f1)
sed -i -e "s/^pkgver=.*/pkgver=$version/" -e 's/^pkgrel=.*/pkgrel=1/' \
    -e "s/^sha256sums=.*/sha256sums=('$sum')/" "$out/PKGBUILD"

# makepkg refuses to run as root.
id -u builder >/dev/null 2>&1 || useradd -m builder
chown -R builder "$out"
su builder -c "cd '$PWD/$out' && makepkg --printsrcinfo > .SRCINFO"
grep -qx "	pkgver = $version" "$out/.SRCINFO"
grep -qx "	sha256sums = $sum" "$out/.SRCINFO"
echo "$out: $name $version, source sha256 $sum"
