#!/bin/bash
# build-rootfs-e2.sh — arma rootfs RiverOs E2 (sin procd/netifd/uci/apk)
# Uso: ./build-rootfs-e2.sh <rootfs_dest> [openwrt_tree]
set -Eeuo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DEST="${1:-/tmp/rootfs-e2}"
OPENWRT="${2:-/home/proyectos/openwrt}"
case "$DEST" in
    /*) ;;
    *) echo "ERROR: DEST debe ser ruta absoluta (got: $DEST)"; exit 1;;
esac
[ "$DEST" = "/" ] && { echo "ERROR: DEST no puede ser /"; exit 1; }
SRC="$OPENWRT/build_dir/target-mipsel_24kc_musl/root-ramips"

[ -d "$SRC" ] || { echo "ERROR: no root-ramips en $SRC"; exit 1; }
rm -rf "$DEST"
mkdir -p "$DEST"/{bin,sbin,usr/bin,usr/sbin,etc/dropbear,etc/config,etc/udhcpc,lib/functions,lib/preinit,proc,sys,dev,tmp,run,var/run,var/log,root}

# binarios (ya compilados por toolchain RiverOs/OpenWrt — GPL, mismos que redistribuimos)
cp "$SRC/bin/busybox" "$DEST/bin/" || { echo "ERROR: falta busybox en $SRC"; exit 1; }
cp "$SRC/usr/sbin/dropbear" "$DEST/usr/sbin/" || { echo "ERROR: falta dropbear en $SRC"; exit 1; }

# libs dinamicas (musl) — criticas: sin ellas el rootfs no ejecuta NADA
for l in ld-musl-mipsel-sf.so.1 libc.so libgcc_s.so.1; do
  cp -a "$SRC/lib/$l" "$DEST/lib/" || { echo "ERROR: falta lib $l en $SRC"; exit 1; }
done

# nuestro /init y preinit mínimo de OpenWrt
cp "$REPO/core/rootfs-riveros/init" "$DEST/init" || { echo "ERROR: falta init"; exit 1; }
chmod 0755 "$DEST/init"
cp "$SRC/etc/preinit" "$DEST/etc/preinit" || { echo "ERROR: falta etc/preinit"; exit 1; }
chmod 0755 "$DEST/etc/preinit"
cp "$SRC/lib/functions.sh" "$DEST/lib/functions.sh" || { echo "ERROR: falta lib/functions.sh"; exit 1; }
cp "$SRC/lib/functions/preinit.sh" "$DEST/lib/functions/preinit.sh" || { echo "ERROR: falta lib/functions/preinit.sh"; exit 1; }
cp "$SRC/lib/functions/system.sh" "$DEST/lib/functions/system.sh" || { echo "ERROR: falta lib/functions/system.sh"; exit 1; }
for f in 10_indicate_preinit 70_initramfs_test 99_red_manual; do
  cp "$REPO/core/rootfs-riveros/lib/preinit/$f" "$DEST/lib/preinit/$f" ||
    { echo "ERROR: falta preinit $f"; exit 1; }
done
chmod 0755 "$DEST/lib/preinit/"*

# config minima: banner propio RiverOs + passwd/shadow/group REALES del rootfs
# (login root = mismo que netboot v33 usa via .env — verificado SSH)
cp "$REPO/core/rootfs-riveros/banner" "$DEST/etc/banner" 2>/dev/null || echo "WARN sin banner"
cp "$SRC/etc/passwd" "$DEST/etc/passwd" || { echo "ERROR: falta passwd en $SRC"; exit 1; }
cp -a "$SRC/etc/shadow" "$DEST/etc/shadow" || { echo "ERROR: falta shadow en $SRC (login root imposible)"; exit 1; }
cp "$SRC/etc/group" "$DEST/etc/group" || { echo "ERROR: falta group en $SRC"; exit 1; }

# udhcpc default.script propio (ifconfig-based, sin ip/netifd)
cp "$REPO/core/rootfs-riveros/udhcpc-default.script" "$DEST/etc/udhcpc/default.script"
chmod 0755 "$DEST/etc/udhcpc/default.script"

# applets busybox esenciales (symlinks)
cd "$DEST/bin"
# applets =y verificados en CONFIG_BUSYBOX_DEFAULT_* del .config OpenWrt (strings NO es fiable)
# (sh ok: FEATURE_SH_IS_ASH; hostname NO compilado -> no crear symlink muerto)
for a in sh ash cat ls mkdir mknod mount umount sleep echo ifconfig brctl udhcpc grep cut sed ps kill reboot poweroff dmesg date route tr; do
  ln -sf busybox "$a"
done
# applets extra en dirs del PATH del init (udhcpc busca en /usr/bin tambien)
ln -sf /bin/busybox "$DEST/usr/bin/udhcpc" 2>/dev/null || true
ln -sf /bin/busybox "$DEST/sbin/brctl" 2>/dev/null || true
ln -sf /bin/busybox "$DEST/sbin/route" 2>/dev/null || true

echo "rootfs E2: $(du -sh "$DEST" | cut -f1) — archivos: $(find "$DEST" -type f | wc -l)"
