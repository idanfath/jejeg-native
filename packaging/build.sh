#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf dist; mkdir -p dist
python3 packaging/licenses.py > dist/THIRD-PARTY.txt

tar=dist/jejeg; mkdir $tar
cp target/release/jejeg target/release/jejeg-app LICENSE dist/THIRD-PARTY.txt $tar
tar -C dist --owner=0 --group=0 -czf dist/jejeg-linux-x86_64.tar.gz jejeg

deb=dist/deb; doc=$deb/usr/share/doc/jejeg
install -Dm755 -t $deb/usr/bin target/release/jejeg target/release/jejeg-app
install -Dm644 src/icon.svg $deb/usr/share/icons/hicolor/scalable/apps/jejeg.svg
install -Dm644 packaging/jejeg.desktop $deb/usr/share/applications/jejeg.desktop
install -Dm644 LICENSE $doc/copyright
install -Dm644 -t $doc dist/THIRD-PARTY.txt
mkdir -m755 $deb/DEBIAN
cat > $deb/DEBIAN/control <<END
Package: jejeg
Version: $version
Architecture: amd64
Maintainer: idanfath <idanfath@users.noreply.github.com>
Installed-Size: $(du -sk $deb/usr | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libfontconfig1, libxkbcommon0
Recommends: libxkbcommon-x11-0, pipewire-bin | pulseaudio-utils | alsa-utils
Section: utils
Priority: optional
Homepage: https://github.com/idanfath/jejeg-native
Description: Posture reminders through the webcam
 Watches your head through the webcam and reminds you to sit up.
 The picture never leaves your computer.
END
dpkg-deb --root-owner-group --build $deb dist/jejeg_amd64.deb
rm -r $deb $tar dist/THIRD-PARTY.txt
(cd dist && sha256sum jejeg* > SHA256SUMS)
