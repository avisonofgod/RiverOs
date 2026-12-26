# RiverOs — build 22.03.3 (ruta B: ingeniería inversa del funcional)

> **OBSOLETO (2026-12-25).** Esta nota es del 2026-08-31: el kernel 6.12.94
> propio SI arranca por netboot (RAM) y tambien de NAND — ver `kernel-build.md`
> y `nand-flash.md`. Se conserva solo como historial de la decision.

Estado: 2026-08-31. Kernel 6.12.94 propio NO arranca por netboot (solapamiento
de descompresión: vmlinux 12.9MB a 0x80001000 pisa el payload en 0x80b73c80).
DECISIÓN: reducir el 22.03.3 funcional (kernel 5.10.161) de a poco.

## Árbol y config

- Árbol: /home/proyectos/openwrt-22.03.3 (clone depth1 v22.03.3)
- .config: target ramips/mt7621 + mikrotik_routerboard-750gr3 + INITRAMFS=y
- Reducción: 86 → 66 → 39 paquetes (quitar luci/firewall/dnsmasq/nf-*/usb-*)

## Parches aplicados (CRÍTICOS)

1. `build_dir/.../linux-5.10.161/arch/mips/boot/compressed/Makefile`
   VMLINUZ_LOAD_ADDRESS := 0x80b71000 (fijo, NO calc_vmlinuz_load_addr)
   - El calc da 0x80a71000 con initramfs reducido (entry rechazado por RouterBOOT)
   - En 5.10 NO existe CONFIG_ZBOOT_LOAD_ADDRESS (símbolo 5.16+)

2. `target/linux/ramips/mt7621/base-files/lib/preinit/99_red_manual.sh`
   - Red manual en PREINIT (brctl/ifconfig + dropbear -R)
   - hook: boot_hook_add initramfs red_manual  ← CRÍTICO
   - NO usar preinit_main: el 70_initramfs_test hace `break` y corta los hooks posteriores

3. `target/linux/ramips/mt7621/base-files/etc/shadow`: root rbadmin2026 ($6$)

4. `target/linux/ramips/mt7621/base-files/etc/config/network` + rc.local: OBSOLETOS
   (el /etc/rc.d/ del initramfs queda VACÍO — los postinst no corren en el build;
   ningún servicio rc.d arranca: ni network ni dropbear)

## Lecciones (pitfalls)

- files/ raíz del árbol NO se copia al rootfs (solo funciona en ImageBuilder).
  Usar target/linux/ramips/mt7621/base-files/
- Puertos DTB 22.03.3: wan=ether1, lan2-lan5=ether2-5 (NO hay lan1)
- IP del servidor 192.168.88.2 choca con wan del router: usar .3
- dnsmasq de netboot se atasca tras horas: reiniciar loader
- enp0s31f6 puede quedar NO-CARRIER (cable) — el "ruido DHCP" 98:e7:43 ES el propio PC
- make check NO existe en RiverOs (sin suite); verificación = readelf + netboot físico

## Validado

- 86 paq (5.19MB): bootea + red + SSH ✓
- 66 paq (4.58MB): bootea + red + SSH ✓
- 39 paq (4.14MB, 00d493d7): pendiente netboot
- SSH: root@192.168.88.3 rbadmin2026 (cable en ether1=wan)

## Duck.ai

- Límite diario 2026-08-31 20:00. Chat nuevo tras llenarse.
- Herramienta: scripts/bidi_chat_duck.py (click trusted por coordenadas)

## SOLUCION DEL KERNEL 6.12 (2026-08-31)

Load-y 0xffffffff81000000 (16MB) FUE INSUFICIENTE: el vmlinuz (5.17MB con
initramfs) cargado en 0x80b71000 ocupa hasta 0x810A0000 (16.6MB); el destino
de descompresion 0x81000000 queda DENTRO del vmlinuz → solape → kernel sin red.

FIX: load-y = 0xffffffff82000000 (32MB) — parche 935-load-y-mt7621-82000000.patch
Destino 0x82000000 + vmlinux 13.4MB = 0x82D60000 < vmlinuz fin 0x810A0000 ✓

## ✅ KERNEL 6.12.94 PROPIO ARRANCA (2026-08-31)

VALIDADO: Linux RiverOs 6.12.94 #0 SMP mips — netboot en RB750Gr3, red DHCP
(wan=ether1 → 192.168.88.128), SSH dropbear (root/rbadmin2026).

RECETA COMPLETA (los 6 fixes):
1. Entry vmlinuz = 0x80b71000 (CONFIG_ZBOOT_LOAD_ADDRESS)
2. CONFIG_MIPS_RAW_APPENDED_DTB=y (lzma-loader SOLO copia DTB con RAW)
3. load-y MT7621 = 0xffffffff82000000 (32MB — ANTI-SOLAPE: vmlinux 13.4MB a
   0x82000000, arriba del vmlinuz 5.17MB que termina en 0x810A0000)
   (16MB fue insuficiente: 0x81000000 < 0x810A0000)
4. DTB del 6.12: compilar DTS del árbol (cpp -I$D -I$K/include + dtc)
5. preinit 99_red_manual.sh (hook initramfs) + shadow rbadmin2026
6. Initramfs del árbol (make completo — el initramfs VACÍO era carrera de targets)

Bin: riveros-6.12.94-v10-initramfs-kernel.bin (f2f800db, 5.17MB)

## ✅ v13 VALIDADO (2026-08-31 18:45)

Kernel 6.12.94 propio + initramfs reducido (43 paq) por netboot:
- DHCPACK .130, SSH OK (dropbear rbadmin2026)
- quitados: kmod-usb*, gpio-button, leds, apk-mbedtls, uclient, getrandom,
  procd-seccomp, logd
- bin: riveros-6.12.94-v13 (sha 259f34db, 4.92MB, entry 0x80b71000)

PISO del 6.12 (deps duras): base-files, busybox, dropbear, procd (ucode,
libubus, urngd, ubox), ubus/ubusd, uci, netifd (dep de base-files),
fstools/fwtool/keyring/usign/ubi-utils/jsonfilter/jshn (deps de base-files),
libmbedtls (dropbear), libnl-tiny (netifd), kernel.

NOTA build: el initramfs del bin se congela (touch @1782344232 + cmp -s);
para cambiar paquetes: package/install + borrar vmlinux-initramfs* y
usr/initramfs_data.cpio* + target/linux/install (o clean+world completo).

## ✅ v14 VALIDADO (2026-08-31 19:05)

Corte real del 6.12 (52→43 paq, 4.68MB, sha 4863052b):
quitados: kmod-usb*, gpio-button, leds, apk-mbedtls, uclient, uclient-fetch,
getrandom, urandom-seed, procd-seccomp, mtd, logd, libuclient.
SSH OK .131 (dropbear rbadmin2026).

PISO 6.12 (irreducible, deps duras): base-files, busybox, dropbear, procd,
ubus/ubusd, uci, netifd, fstools, fwtool, openwrt-keyring, usign, ubi-utils,
jsonfilter, jshn, ucode + ucode-mod-{ubus,uci,uloop}, libubus, libubox,
libuci, libjson-c, libjson-script, libblobmsg, libmbedtls, libnl-tiny,
libudebug, libc, libgcc1, zlib, kernel, kmod-nls-base, ubox, urngd, ubus.

## ESTADO FINAL CONSOLIDADO (2026-08-31 23:00)

FUNCIONAL (validado con SSH en hEX):
- v14 = riveros-6.12.94-MINIMAL-FUNCIONAL (sha 4863052b, 4.68MB)
  kernel 6.12.94 CONFIG GENERICO (2286 simbolos) + initramfs 43 paq
  (usb/gpio/leds/apk/uclient/getrandom/urandom/mtd/logd/seccomp quitados)
  red DHCP + SSH dropbear OK.

EXPERIMENTAL (kernel minimo, SIN RED — pendiente):
- kernel-min-6.12.config (465 =y desde ~1100): vmlinux 58.6MB -> 40.2MB
  pero el DSA/eth no levanta: faltan deps del MT7530 MMIO.
  Fixes aplicados: MEDIATEK_GE_PHY=y (phy gmac), NET_DSA_MT7530_MMIO=y +
  select REGMAP_MMIO (parche 0001, bug del backport RiverOs).
  v16 (4.39MB) y v17/v18 sin DHCP — el eth no trae enlace.
  PENDIENTE: verificar dmesg del DSA (consola serie no disponible);
  probar mas deps: NET_DSA_TAG_MTK, MTD_SPI_NOR, GPIO_MT7621, RESET_MT7621.

PARA REPRODUCIR v14: config-6.12 = core/configs/kernel/mt7621-rb750gr3.config
(FULL) + .config del arbol con los cortes de paquetes (43) + preinit + shadow.

## v19 — IDENTIDAD RiverOs (2026-08-31)

CONFIG_VERSION_DIST="RiverOs" + CONFIG_VERSION_NUMBER="25.12-RiverOs" en el
.config del arbol. El binario generado: riveros-ramips-...-750gr3-initramfs-
kernel.bin (prefijo riveros-, sha 5634e590, 4.90MB). Verificado sin netboot:
- readelf: entry 0x80b71000, .appended_dtb PROGBITS (0x3203), < 6.66MiB
- rootfs/initramfs: DISTRIB_ID='RiverOs', preinit 99_red_manual, shadow,
  dropbear — los archivos validados en hardware (v14 arranco con SSH)
- Reproducible: mismo arbol + .config -> mismo binario (pipeline deterministico)
