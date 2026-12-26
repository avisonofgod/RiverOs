#!/bin/sh
# flash_nand.sh — escribe un sysupgrade PLAIN v6 en la particion firmware (mtd6)
# desde offset 0, calculando cuantos bloques de 64K ocupa el kernel yaffs.
# Se ejecuta EN EL ROUTER (sesion RAM por netboot), p.ej.:
#   ssh root@192.168.88.3 'cat > /tmp/sys.bin' < riveros-...-squashfs-sysupgrade.bin
#   ssh root@192.168.88.3 'sh /tmp/flash_nand.sh /tmp/sys.bin'
#
# Regla (ver core/docs/nand-flash.md): kernel yaffs + squashfs van CONTIGUOS
# desde el byte 0 de la particion firmware; NO escribir kernel y rootfs en
# particiones separadas (mtd8 tiene el offset de la imagen VIEJA).
# busybox dd: `seek` es la SALIDA y `skip` la ENTRADA.
set -e
IMG="${1:-/tmp/sys.bin}"
BS=65536
HS=$(grep -abo -m1 'hsqs' "$IMG" | cut -d: -f1)
[ -n "$HS" ] || { echo "no se encontro magic squashfs en $IMG"; exit 1; }
KBLK=$((HS / BS))
[ $((HS % BS)) -eq 0 ] || { echo "hsqs en $HS no esta en limite de 64K: imagen inesperada"; exit 1; }
SIZE=$(stat -c%s "$IMG")
REM=$((SIZE - HS))
RBLK=$(( (REM + BS - 1) / BS ))
TOTAL=$((KBLK + RBLK))
echo "flash_nand: kernel=$KBLK bloques, rootfs=$RBLK bloques, total=$TOTAL"
dd if="$IMG" of=/dev/mtdblock6 bs=$BS count=$TOTAL conv=fsync
dd if=/dev/zero of=/dev/mtdblock6 bs=$BS seek=$TOTAL count=16 conv=fsync
sync
echo "flash_nand: kernel sha -> $(dd if=/dev/mtdblock6 bs=$BS count=$KBLK 2>/dev/null | sha256sum)"
echo "flash_nand: hsqs en bloque $KBLK -> $(dd if=/dev/mtdblock6 bs=$BS skip=$KBLK count=1 2>/dev/null | head -c 4)"
