#!/bin/bash
# The proof for the library of the tray, with the installers of an earlier run in `installers/`. The
# clean Ubuntu is made as in `ci.yml`.
root=/clean user=$(id -u)
in_root() { sudo chroot "$root" "$@"; }
smoke() {
  echo "######## $1"
  in_root runuser -u tester -- env -i USER=tester HOME=/home/tester LANG=C.UTF-8 \
    PATH=/usr/local/bin:/usr/sbin:/usr/bin XDG_RUNTIME_DIR="/run/user/$user" \
    xvfb-run -a dbus-run-session -- xtask smoke "$2" 2>&1 | grep -v 'dbus-daemon\|^  '
  echo "######## ended with ${PIPESTATUS[0]}"
}
clean() {
  in_root apt-get autoremove -y --purge > /dev/null
  packages=$(in_root dpkg-query --show --showformat='${Package}\n')
  if grep -E -- '-dev$|webkit|^libgtk|indicator' <<< "$packages"; then
    echo 'the clean Ubuntu has these packages before the install, so it proves nothing'
    return 1
  fi
}
# variant <name> <sed script for the line Depends>
variant() {
  in_root sh -ec 'rm -rf "/home/tester/$2"; mkdir "/home/tester/$2"; cd "/home/tester/$2"
    dpkg-deb -R "$1" files; sed -i "/^Depends:/ $3" files/DEBIAN/control
    grep ^Depends: files/DEBIAN/control
    dpkg-deb --root-owner-group -b files x.deb && sha256sum x.deb > SHA256SUMS
    chown -R tester .' sh "/installers/$deb" "$1" "$2"
}

. /etc/os-release
set -e
time sudo debootstrap --variant=minbase --force-check-gpg --components=main,universe \
  "$VERSION_CODENAME" "$root" http://azure.archive.ubuntu.com/ubuntu | tail -3
for folder in dev proc sys; do sudo mount --rbind "/$folder" "$root/$folder"; done
sudo cp -L /etc/resolv.conf /etc/machine-id "$root/etc/"
time in_root apt-get install -y --no-install-recommends \
  sudo procps iproute2 xvfb xauth dbus-daemon at-spi2-core fuse3 | tail -3
in_root useradd --create-home --uid "$user" tester
echo 'tester ALL=(ALL) NOPASSWD: ALL' | sudo tee "$root/etc/sudoers.d/tester"
sudo install -d -o "$user" -m 700 "$root/run/user/$user"
sudo cp "$(command -v node)" target/debug/xtask "$root/usr/local/bin/"
sudo mkdir "$root/installers"
sudo mount --bind installers "$root/installers"
deb=$(basename installers/*.deb)
image=$(basename installers/*.AppImage)

variant cut 's/libwebkit2gtk-4.1-0, //'
variant tray 's/$/, libayatana-appindicator3-1/'
set +e

clean
time smoke 'the .deb without WebKit among its dependencies: has to fail' /home/tester/cut/x.deb
clean
time smoke 'the .deb as it is built' "/installers/$deb"
echo "packages of the tray after it: $(in_root dpkg-query -W -f '${Package} ' '*indicator*' 2>&1)"
clean
time smoke 'the .deb that also names libayatana-appindicator3-1' /home/tester/tray/x.deb
clean
in_root apt-get install -y --no-install-recommends \
  libegl1 libfontconfig1 libfribidi0 libharfbuzz0b libwayland-client0 | tail -3
smoke 'the .AppImage as it is built' "/installers/$image"
in_root apt-get install -y --no-install-recommends libayatana-appindicator3-1 | tail -8
smoke 'the .AppImage on a system that has the library of the tray' "/installers/$image"

echo '######## a clean Ubuntu that is not clean'
clean
echo "######## clean ended with $?"
in_root apt-get purge -y libayatana-appindicator3-1 > /dev/null
in_root apt-get install -y libgtk-3-0t64 > /dev/null
clean
echo "######## clean ended with $?"
exit 0
