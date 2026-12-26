# RiverOs — Escritura de NAND/flash (RB750Gr3) y recuperacion

Estado: 2026-12-25. Escrito tras la sesion de recuperacion que termino con
OpenWrt 22.03.3 arrancando desde flash (DHCP + ping OK) y con el bin v33
reconstruido del repo listo para flashear.

## 1. Hardware REAL de este equipo (corrige hardware-rb750gr3.md)

`hardware-rb750gr3.md` decia "16 MB NAND (MTD/UBI)". **Es falso para el
RB750Gr3**: el flash es **SPI-NOR** y no hay UBI.

```
spi-nor spi0.0: w25q128jv (16384 Kbytes)
2 fixed-partitions partitions found on MTD device spi0.0
```

Mapa real (`cat /proc/mtd`, OpenWrt 22.03.3):

| mtd | tamano | erasesize | nombre |
|---|---|---|---|
| mtd0 | 0x040000 | 64 KiB | RouterBoot |
| mtd1 | 0x00f000 | 64 KiB | bootloader1 |
| mtd2 | 0x001000 | 64 KiB | hard_config |
| mtd3 | 0x00f000 | 64 KiB | bootloader2 |
| mtd4 | 0x001000 | 64 KiB | soft_config |
| mtd5 | 0x001000 | 64 KiB | bios |
| mtd6 | 0xfc0000 | 64 KiB | firmware |
| mtd7 | 0x340000 | 64 KiB | kernel |
| mtd8 | 0x00c80000 | 64 KiB | rootfs |
| mtd9 | 0x00830000 | 64 KiB | rootfs_data |

`firmware` (0x40000..0x1000000) es la particion que se flashea; el DTS de
OpenWrt la declara `compatible = "mikrotik,minor"` y el splitter
`mtdsplit_minor.c` la parte en `kernel` + `rootfs` buscando el magic de
squashfs (`hsqs`) en un limite de bloque de borrado; `rootfs` se parte a su
vez en `squashfs` + `rootfs_data` (jffs2, overlay).
`soft_config` (mtd4) es TLV: `"Soft"` + crc32 (offset 4, LE) + entradas
`id/len/valor`; id 6 = version RouterBoot ("6.47.10"), id 3 = 1, id 2 = 2.
El crc32 es sobre los 4096 B del bloque con los bytes 4..7 en cero
(verificado: 0xfe07c5dc).

## 2. Layout del sysupgrade PLAIN v6 (el unico que vale aqui)

RouterBOOT 6.47.10 -> **PLAIN v6**, NUNCA `-v7` (brick, ver security.md).

`openwrt-...-squashfs-sysupgrade.bin` = 

1. kernel empaquetado **en yaffs** (`Build/yaffs-filesystem` con
   `yafut -C 1040 -B 64k -E -P -S -L`, fichero `/kernel`), entry
   `0x80b71000`, tamaño = N bloques de 64 KiB (v33 = 45, 22.03.3 = 43);
2. `pad-to 64K`;
3. **squashfs** (`hsqs`) justo en el bloque N;
4. `pad-rootfs` + metadata `fwtool` al final (se descarta al escribir).

Comprobacion sin flashear:

```sh
Y=$ARBOL/staging_dir/host/bin/yafut
dd if=sysupgrade.bin of=/tmp/kpart bs=65536 count=45
$Y -d /tmp/kpart -l -C 1040 -B 64k -E -P -S -L         # lista /kernel
$Y -d /tmp/kpart -r -i kernel -o /tmp/k -C 1040 -B 64k -E -P -S -L
readelf -h /tmp/k | grep Entry        # debe ser 0x80b71000
```

## 3. REGLA: se escribe el firmware COMPLETO desde offset 0

`sysupgrade` escribe la imagen seguida en la particion `firmware`
(PART_NAME=firmware, mtd6) desde el byte 0. Por tanto el kernel yaffs y el
squashfs quedan **contiguos**, con el squashfs en el bloque que marca la
propia imagen (`hsqs` en 45*64K para v33; 43*64K para 22.03.3).

NO escribir kernel a mtd7 y rootfs a mtd8: `mtd8` es un offset calculado
por el splitter LEYENDO EL FLASH VIEJO (p. ej. 0x340000 con la imagen
anterior) y deja un hueco de bloques entre kernel y squashfs.

Flujo correcto (probado 2026-12-25 con 22.03.3):

```sh
# 1) arrancar en RAM por netboot (initramfs-kernel.bin via dhcp-boot)
# 2) subir el sysupgrade COMPLETO (no hay sftp-server: usar ssh + cat)
ssh root@192.168.88.3 'cat > /tmp/sys.bin' < openwrt-...-squashfs-sysupgrade.bin
# 3) escribir desde offset 0 de firmware
dd if=/tmp/sys.bin of=/dev/mtdblock6 bs=65536 count=90 conv=fsync   # 43+47 (22.03.3)
# 4) rootfs_data a cero (busybox dd: seek = SALIDA)
dd if=/dev/zero of=/dev/mtdblock6 bs=65536 seek=90 count=16 conv=fsync
# 5) verificar
dd if=/dev/mtdblock6 bs=65536 count=43 | sha256sum        # sha del kernel
dd if=/dev/mtdblock6 bs=65536 skip=43 count=1 | head -c4  # "hsqs"
sync; reboot
```

`count` = bloques del kernel + bloques del squashfs redondeados al alza
(v33: 45 + 27 = 72; 22.03.3: 43 + 47 = 90).

## 4. Pitfalls que costaron la sesion

- **busybox `dd`: `skip` es ENTRADA, `seek` es SALIDA**. Un
  `dd if=/dev/zero of=/dev/mtdblock6 skip=90 …` NO salta en la salida:
  escribe ceros desde el bloque 0 y borra el payload recien escrito.
  Sintoma: `head -c16 /dev/mtdblock6` = todo ceros.
- **`sysupgrade -n` desde un initramfs arrancado por netboot falla**:
  `Command failed: ubus call system sysupgrade { … } (Connection failed)`
  porque en el arranque por preinit no se registra el objeto `system` de
  ubus (`ubus list` solo muestra hotplug.*/network). Ahi toca dd manual.
  Desde un sistema en NAND (procd completo) `sysupgrade -n` si funciona y
  es la ruta limpia (hace `mtd erase firmware` porque rootfs_type=tmpfs,
  escrito en target/.../lib/upgrade/platform.sh para
  `mikrotik,routerboard-750gr3`).
- **Erase completo del firmware** antes de escribir (252 bloques de 64 KiB
  en mtd6) cuando el contenido previo es de otra imagen: los restos dejan
  rootfs_data/jffs2 viejo.
- **El push de reset del RB750Gr3 es ETHERBOOT, no netinstall**: emite
  BOOTP `vendor class MMipsBoot`, baja el fichero por TFTP y salta a RAM.
  Baja el npk completo (probado 7.12.1 y 6.47.10, 20 136 bloques) y NO lo
  escribe en flash: reinicia y repite. Con un `.bin` arrancable
  (initramfs-kernel.bin) si ejecuta el kernel en RAM.
- **Netinstall = dnsmasq 2.91 con `bootp-dynamic`** + runner que lo
  relanza en cada subida de carrier (ver recovery-netboot.md); el TFTP de
  dnsmasq negocia `blksize 1452` y el bootloader lo acepta; si se sirve a
  mano sin OACK el cliente pide 512 y funciona igual (tarda el triple).
- **`blksize`**: RouterBOOT pide `blksize 1452`; un servidor propio debe
  ignorar opciones que no implementa y NO contar ACKs duplicados/atrasados
  como reintentos (bug visto: aborto en el bloque 1585).
- **Puertos DSA y firewall**: con el cable en ether1 (= `wan`) el firewall
  de OpenWrt rechaza ssh (Connection refused) y solo se ve DHCP; para
  entrar por ssh hay que pasar el cable a ether2/3 (lan: 192.168.1.1 en
  OpenWrt 22.03.3, 192.168.10.1 en RiverOS).
- **RiverOS en RAM**: `preinit 99_red_manual.sh` monta br-lan 192.168.10.1
  (lan2-5) y wan 192.168.88.3 (ether1) y lanza `dropbear -R`; en NAND
  manda netifd con la UCI y `dropbear-manual` usa `-s -g` (solo clave).
  Password dev del overlay: `rbadmin2026` (configs/files/etc/shadow).
- **Watchdog**: RouterBOOT deja el WDT MT7621 activo (~65 s); sin procd
  que lo alimente el equipo reinicia.
- **No hay UART/consola serie**: sin mensajes del kernel; el diagnostico es
  comparar hashes de mtd contra el bin y contar descargas TFTP.

## 5. Versiones de initramfs probadas por netboot

| imagen | resultado RAM |
|---|---|
| openwrt 21.02.7 rb750gr3 initramfs | arranca y pide DHCP (OpenWrt) pero muere ~5 s |
| openwrt 22.03.3 rb750gr3 initramfs | **arranca, DHCP, ssh y estable** |
| openwrt 23.05.6 rb750gr3 initramfs | baja completo y reinicia en silencio |
| riveros-6.12.94-initramfs-kernel.bin (v33 rebuild) | **arranca, DHCP, ssh** |

## 6. Bin v33 reconstruido (2026-12-25)

El binario FUNCIONAL original (sha 6c8492de…31b3, 4 200 220 B) no esta en
git ni en el host: solo `core/perfiles/v33/bin/{SHA256,BUILD.json}`.
Reconstruido con el contrato de `ARBOL.md` (OpenWrt
6bad5f205030b2c2636491f4eaf36c22f14a5d9b + parche mt7621.mk `-kmod-usb3` +
`core/scripts/build-kernel.sh`):

- 1er rebuild (kernel.config SIN squashfs):
  initramfs 4 201 820 B sha `0ad666f7…f498c`, sysupgrade 4 719 220 B sha
  `0c3d5910…5948`. **NO arranca de NAND** (ver sec. 6b).
- 2do rebuild (kernel.config CON `CONFIG_SQUASHFS=y` + `CONFIG_JFFS2_FS=y`):
  - initramfs-kernel.bin 4 270 252 B sha256
    `a363915378051779b735741e96927094b976242260f6d355ad5052185f490e40`
  - squashfs-sysupgrade.bin 4 457 076 B sha256
    `349034868fdc2d253e5a0ed0ed5474c4eea315ad7318c75acae8cb6b713bd6a6`
  - layout: 46 bloques de kernel yaffs + 23 de squashfs = 69 bloques
    (`hsqs` en 46*64K); kernel part sha256
    `de399643bc8d6474dd23006b0c4553419b388cf24e3d9a2008ec2a6d08618830`
  - PASS gate: entry=0x80b71000, dtb=1, size=4 270 252 < 6 987 776.
  - **Verificado arrancando de NAND**: ping 192.168.88.3 (wan/ether1) 3/3,
    0.27 ms, sin BOOTP nuevo (no netboot) tras el reboot.
- Ninguno de los dos es bit-identico al 6c8492de; el contenido de /kernel se
  extrae del yaffs y su entry es 0x80b71000 (verificado con yafut).

## 6b. POR QUE no arrancaba de NAND el primer rebuild

`core/perfiles/v33/kernel.config` traia `# CONFIG_SQUASHFS is not set` y
`# CONFIG_JFFS2_FS is not set` (perfil "minimo"). Ese kernel solo sirve
para initramfs en RAM: al arrancar de flash no puede montar el squashfs
(raiz) ni el overlay jffs2 -> panic inmediato sin mensaje (no hay UART) y
el equipo solo cicla (link UP ~10 s, 0 ARP, 0 DHCP).
Sintoma inequivoco: el MISMO bin arranca por netboot (RAM) y no arranca
escrito en NAND, mientras OpenWrt 22.03.3 (kernel con squashfs) si arranca
de NAND con el mismo metodo de escritura.
Fix: `CONFIG_SQUASHFS=y` y `CONFIG_JFFS2_FS=y` en el kernel.config del
perfil; rebuild; reflashear (sec. 3). Comprobar en el build:
`grep -E '^CONFIG_(SQUASHFS|JFFS2_FS)=y' build_dir/.../linux-6.12.94/.config`.

## 6c. NAND funcional: OVERLAY_FS + overlay jffs2 + ssh (2026-12-25 23:30)

Tercer requisito del kernel, tras SQUASHFS/JFFS2: **`CONFIG_OVERLAY_FS=y`**.
Sin overlayfs, `mount_root` no puede fusionar squashfs+jffs2 y `/` queda
read-only (síntoma: el RB arranca y hace ping, pero `ssh` da REFUSED porque
dropbear no puede crear host keys en `/etc/dropbear`; y los scripts no
pueden escribir en `/etc`). En RAM no se nota porque el initramfs es ramfs.

Primer arranque tras borrar rootfs_data:

```
mount_root: jffs2 not ready yet, using temporary tmpfs overlay
... jffs2_build_filesystem(): erasing all blocks after the end marker...
... mount_root: switching to jffs2 overlay          (siguiente reboot)
```

Es decir: el primer boot usa overlay tmpfs (cambios no persisten), el
segundo ya monta `/dev/mtdblock9 on /overlay type jffs2` y persiste.

Estado verificado (cable en ether1 = wan):
- `ssh -i ~/.ssh/id_ed25519 root@192.168.88.3` OK (dropbear estandar, S19,
  con `/etc/config/dropbear` enable=1; `dropbear-manual` solo es fallback y
  registra "ya corriendo").
- `br-lan` (lan2-5) con 192.168.10.1 via `config device`; `ip link` muestra
  eth0 (cpu), wan, lan2..lan5 master br-lan.
- **No hay firewall en la imagen** (sin nft/dnsmasq/pppd/odhcpd): por eso
  el ssh entra tambien por wan, sin cambiar el cable a la LAN.
- `rename-ports` tenia el guard invertido (renombraba cuando la UCI usa
  wan/lan2-5): corregido; ahora cancela con la UCI actual.
- bin v33 actual: initramfs 4 307 868 B sha `56c5dd8b…7797`;
  sysupgrade 4 522 612 B sha `5b87ffbc…0157`, 47 bloques kernel
  (sha `91134def…919d`) + 23 squashfs = 70 bloques.
- Al reflashear el firmware con dd, en el PRIMER boot `mount_root` rehace
  rootfs_data (`jffs2 not ready yet, using temporary tmpfs overlay`) y tarda
  ~95 s en formatear; luego `switching to jffs2 overlay`. NO es fallo: esperar.
  El 2o boot ya monta jffs2 en ~9 s. `sync; reboot` antes de flashear.

## 7. Ruta minimal -> completo

1. `dhcp-boot=riveros-6.12.94-initramfs-kernel.bin` (versionado en
   `core/perfiles/v33/bin/riveros-6.12.94-minimal-initramfs-kernel.bin`,
   sha `ef9012c7…5ccf69`, ver `MINIMAL.SHA256`) + push de reset ->
   RiverOS minimo en RAM (ssh 192.168.88.3 con cable en ether1, o
   192.168.10.1 con cable en ether2).
2. Subir `*-squashfs-sysupgrade.bin` (ssh + `cat >`, dropbear sin scp) y escribirlo en firmware (dd, sec. 3)
   o `sysupgrade -n` si hay ubus/procd.
3. Reboot -> el completo queda en flash (squashfs + rootfs_data jffs2).
4. Con RiverOS en NAND, cada version nueva se instala con `sysupgrade -n`
   normal; netboot + dd queda como rescate.
