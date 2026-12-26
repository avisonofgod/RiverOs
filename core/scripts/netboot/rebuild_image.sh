#!/bin/bash
# Rápido: regenera SOLO la imagen (initramfs + sysupgrade) sin recompilar kernel.
# Hace lo mismo que los pasos 1a-1d y 4 de core/scripts/build-kernel.sh.
set -Eeuo pipefail
REPO="${REPO:-/root/riveros-build}"
OW="${OW:-/root/ow-build}"
TCONF=$REPO/core/perfiles/v33/target.config
cd "$OW"
cp "$TCONF" .config
make defconfig >/dev/null
cp -r "$REPO"/targets/mips/devices/mikrotik-rb750gr3/files/* target/linux/ramips/mt7621/base-files/
chmod 0755 target/linux/ramips/mt7621/base-files/lib/preinit/99_red_manual.sh 2>/dev/null || true
chmod 0755 target/linux/ramips/mt7621/base-files/etc/init.d/* 2>/dev/null || true
rm -rf build_dir/target-mipsel_24kc_musl/root-ramips
make package/base-files/compile -j4 >/tmp/fast-basefiles.log 2>&1 || { tail -20 /tmp/fast-basefiles.log; exit 1; }
make package/install -j4 >/tmp/fast-pkg-install.log 2>&1 || { tail -20 /tmp/fast-pkg-install.log; exit 1; }
RROOT=build_dir/target-mipsel_24kc_musl/root-ramips
for f in banner device_info; do
  [ -f "$REPO/targets/mips/devices/mikrotik-rb750gr3/files/etc/$f" ] && cp "$REPO/targets/mips/devices/mikrotik-rb750gr3/files/etc/$f" "$RROOT/etc/$f"
done
[ -f "$REPO/targets/mips/devices/mikrotik-rb750gr3/files/etc/os-release" ] && cp "$REPO/targets/mips/devices/mikrotik-rb750gr3/files/etc/os-release" "$RROOT/usr/lib/os-release"
[ -f "$REPO/targets/mips/devices/mikrotik-rb750gr3/files/etc/config/system" ] && cp "$REPO/targets/mips/devices/mikrotik-rb750gr3/files/etc/config/system" "$RROOT/etc/config/system"
rm -f build_dir/target-mipsel_24kc_musl/linux-ramips_mt7621/linux-6.12.94/usr/initramfs_data.cpio \
      build_dir/target-mipsel_24kc_musl/linux-ramips_mt7621/linux-6.12.94/usr/initramfs_data.o
make target/linux/install -j4 V=s >/tmp/fast-linux-install.log 2>&1 || { tail -20 /tmp/fast-linux-install.log; exit 1; }
ls -l bin/targets/ramips/mt7621/*initramfs-kernel.bin bin/targets/ramips/mt7621/*squashfs-sysupgrade.bin
IMG=$(ls -t bin/targets/ramips/mt7621/*initramfs-kernel.bin | head -1)
echo "PASS? entry=$(readelf -h $IMG | awk '/Entry point/{print $4}') sha=$(sha256sum $IMG | cut -d' ' -f1) size=$(stat -c%s $IMG)"
