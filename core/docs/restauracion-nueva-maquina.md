# RiverOs — Reconstruir / restaurar en una maquina nueva (RB750Gr3)

Guia autocontenida: desde un host Linux limpio hasta dejar el RB750Gr3
arrancando RiverOs desde flash (NAND/SPI-NOR) con ssh por wan y lan.
Datos de hardware, layout y pitfalls: `nand-flash.md` y
`hardware-rb750gr3.md`. Verificado en hardware el 2026-12-25.

Todo lo necesario vive en este repo:
- `core/perfiles/v33/bin/` — **bins ya compilados** (no hace falta compilar
  para restaurar): `riveros-6.12.94-v33-initramfs-kernel.bin` (netboot/RAM) y
  `riveros-6.12.94-v33-squashfs-sysupgrade.bin` (NAND), con `SHA256` y
  `BUILD.json` (hashes, bloques, layout).
- `core/scripts/build-kernel.sh` — compila kernel 6.12.94 + imagen.
- `core/scripts/netboot/` — loader netboot y helpers:
  `dnsmasq-rb.conf.example`, `dnsmasq_runner.py`, `tftp_plain.py`,
  `arm_bin.py`, `rebuild_image.sh`, `flash_nand.sh`.

## 0. Host: paquetes y NIC de recuperacion

Debian/Ubuntu:
`sudo apt-get install -y build-essential gawk git curl unzip rsync perl python3 \
 libncurses-dev zlib1g-dev libssl-dev libelf-dev bison flex xz-utils file wget bc`
Arch:
`sudo pacman -S --needed base-devel gawk git curl unzip rsync perl python ncurses zlib openssl libelf bison flex xz file wget bc`
(dnsmasq del host sirve si >= 2.91 y soporta `bootp-dynamic`; si no, compilar
2.91 desde fuente: `make COPTS="-DVERSION='\"2.91\"'"` — 2.90 no compila con
gcc 14+.)

NIC dedicada (ej. `enp0s31f6`) con IP fija que sobreviva al NO-CARRIER:
```sh
nmcli dev set enp0s31f6 managed no           # si hay NetworkManager
ip link set enp0s31f6 up
ip addr replace 192.168.88.2/24 dev enp0s31f6
ip route replace 192.168.88.1/32 dev enp0s31f6 src 192.168.88.2   # opcional
# para la LAN de RiverOS (cable en ether2..5):
ip addr replace 192.168.10.2/24 dev enp0s31f6
```
No tocar la ruta por defecto (wifi). RouterBOOT solo hace netboot por **ether1**.

## 1. Obtener el repo

```sh
git clone https://github.com/avisonofgod/RiverOs.git riveros-build   # (redirige desde /riveros)
```

Bins de referencia (si no se compila):
```sh
sha256sum core/perfiles/v33/bin/*.bin     # debe coincidir con bin/SHA256
# initramfs  56c5dd8b7b1dab58f6b63fa92f9e115cb10d28fd82db19f933e1db17e6a37797  4307868 B
# sysupgrade 5b87ffbc019dbdaea3daa6f7ea5364ebef9d3b95c887fe6105478a39d0260157  4522612 B
```

## 2. Loader netboot (dnsmasq BOOTP + TFTP)

Directorio de trabajo del loader (ej. `/root/rb750gr3`): copiar el
initramfs como `riveros-6.12.94-initramfs-kernel.bin` y crear
`dnsmasq-rb.conf` a partir de `core/scripts/netboot/dnsmasq-rb.conf.example`
(claves: `interface=enp0s31f6`, `bind-interfaces`, `port=0`,
`dhcp-range=192.168.88.50,192.168.88.100,...`, **`bootp-dynamic`** (sin el,
MMipsBoot no recibe IP), `dhcp-boot=<archivo>`, `log-dhcp`).
Poner `enable-tftp`/`tftp-root` si se usa el TFTP de dnsmasq; si se usa
`tftp_plain.py`, comentarlos.

```sh
python3 core/scripts/netboot/dnsmasq_runner.py &   # relanza dnsmasq en cada carrier-up
python3 core/scripts/netboot/tftp_plain.py /root/rb750gr3 &   # TFTP 512 B sin OACK
```
`dnsmasq` no arranca con el link caido: por eso el runner. Verificar que la
IP 192.168.88.2 sigue puesta antes de cada ronda.

## 3. Arrancar en RAM (netboot) y flashear la NAND

1. Cable en **ether1**. Apagar, mantener **reset** apretado y dar energia
   (ventana BOOTP 6-7 s). Power-cycle sin reset = boot normal, no pide nada.
2. En el log de dnsmasq: `vendor class: MMipsBoot` ->
   `BOOTP(enp0s31f6) 192.168.88.59 dc:2c:6e:7b:2a:76` ->
   `bootfile name: riveros-6.12.94-initramfs-kernel.bin`; y en el TFTP:
   `OK sent riveros-6.12.94-initramfs-kernel.bin 4308188 B` (8344 bloques).
3. A los ~30 s el RAM responde en `192.168.88.3` (wan, cable ether1) y
   `192.168.10.1` (lan, cable ether2-5). Entrar por ssh (clave o sin
   password, dropbear del initramfs):
   ```sh
   ssh root@192.168.88.3
   ```
4. Subir el sysupgrade y escribirlo (flujo verificado):
   ```sh
   # OJO: dropbear de la imagen NO trae scp/sftp -> usar ssh + cat:
   ssh -i ~/.ssh/id_ed25519 root@192.168.88.3 'cat > /tmp/sys.bin' \
       < core/perfiles/v33/bin/riveros-6.12.94-v33-squashfs-sysupgrade.bin
   ssh -i ~/.ssh/id_ed25519 root@192.168.88.3 'cat > /tmp/flash_nand.sh' \
       < core/scripts/netboot/flash_nand.sh
   # (equivalente: scp si el destino tuviera dropbear con sftp-server)
   ssh root@192.168.88.3 'sh /tmp/flash_nand.sh /tmp/sys.bin'
   ```
   `flash_nand.sh` calcula kernel=47 bloques y rootfs=23 (total 70), hace
   `dd` a `/dev/mtdblock6` desde offset 0, limpia 16 bloques de rootfs_data
   y comprueba el sha del kernel y el magic `hsqs` en el bloque 47.
   Sin red/sftp: `ssh root@192.168.88.3 'cat > /tmp/sys.bin' < bin`.
5. `sync; reboot`. Primer arranque tras borrar rootfs_data: aparece
   `mount_root: jffs2 not ready yet, using temporary tmpfs overlay` y se
   formatea el overlay (~20 s); el **segundo** reboot ya monta jffs2.
6. Verificar:
   ```sh
   ssh root@192.168.88.3 'uname -a; mount | grep overlay; ip link; cat /etc/os-release'
   # y con cable en ether2..5:  ssh root@192.168.10.1
   ```
   Esperado: `Linux RiverOs 6.12.94`, `overlayfs:/overlay on / type overlay`,
   `eth0` (cpu), `wan`, `lan2..lan5` master `br-lan`.

Nota de rescate: el equipo SIEMPRE vuelve a netboot con push de reset; no
hay UART. RouterOS por npk NO se puede instalar desde este bootloader:
el push es etherboot (baja a RAM y salta, no escribe npk) — probado con
7.12.1 y 6.47.10.

## 4. Recompilar el bin (si se cambia config/codigo)

```sh
mkdir -p /root/ow-build && cd /root/ow-build
git init -q && git remote add origin https://github.com/openwrt/openwrt.git
git fetch --depth 1 origin 6bad5f205030b2c2636491f4eaf36c22f14a5d9b
git checkout -q FETCH_HEAD          # "kernel: bump 6.12 to 6.12.94"
# parche del contrato (ARBOL.md): target/linux/ramips/image/mt7621.mk
#   DEVICE_PACKAGES := kmod-usb3 -uboot-envtools  ->  -kmod-usb3 -uboot-envtools
sed -i '2227s/kmod-usb3/-kmod-usb3/' target/linux/ramips/image/mt7621.mk
./scripts/feeds update -a && ./scripts/feeds install -a
```
Build completo (~40-60 min, 8 GB RAM o swap; con 7 GB usar `taskset -c 0-3`):
```sh
cd ../riveros-build
SKIP_PKG=1 taskset -c 0-3 bash core/scripts/build-kernel.sh /root/ow-build
# gate: PASS: entry=0x80b71000 dtb=1 size=< 6987776 sha=...
```
Regenerar solo las imagenes (sin recompilar kernel, ~1 min):
```sh
OW=/root/ow-build REPO=/root/riveros-build bash core/scripts/netboot/rebuild_image.sh
```
Ajustar `dnsmasq-rb.conf` (`arm_bin.py`) y flashear como en la sec. 3.
El build no es bit-reproducible (shas cambian por timests): validar
entry/tamaño + arranque real, no el sha exacto.

## 5. Errores tipicos (evitarlos)

- **Kernel sin `CONFIG_SQUASHFS`/`CONFIG_JFFS2_FS`**: el bin solo arranca en
  RAM; en NAND el kernel no monta raiz -> reboots mudos. `make check` lo
  valida.
- **Kernel sin `CONFIG_OVERLAY_FS`**: arranca de NAND y hace ping, pero
  `/etc` es read-only -> dropbear sin host keys -> `ssh Connection refused`.
- **Escribir kernel y rootfs en mtd7/mtd8 por separado**: el squashfs queda
  desalineado. Siempre el sysupgrade completo en mtdblock6 desde offset 0.
- **`dd` de busybox: `skip` es ENTRADA, `seek` es SALIDA** (un zero-fill
  con `skip=` borra el payload recien escrito).
- **`sysupgrade -n` desde el initramfs** falla (`ubus call system sysupgrade
  ... Connection failed`): no hay objeto `system`. En NAND si funciona.
- **`bootp-dynamic` ausente en dnsmasq**: `no address configured`, el
  bootloader no arranca.
- **NM borrando la IP al caer el carrier** (usar `nmcli dev set .. managed no`
  + `ip addr replace`).
- **Imagen `-v7`** (RouterOS 7): brick. Este RouterBOOT 6.47.10 es PLAIN v6.
- **Cable en ether1 (=wan)**: en OpenWrt con firewall el ssh por wan se
  rechaza; en RiverOs no hay firewall, asi que entra por wan y por lan.
