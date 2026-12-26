# RiverOs — Hardware RB750Gr3

- SoC: MediaTek MT7621, **mipsel_24kc**, 880 MHz dual
- RAM: 256 MB DDR3
- Flash: **16 MB SPI-NOR** (w25q128jv), particiones fijas (`firmware` 0xfc0000 = kernel yaffs + squashfs + rootfs_data jffs2). NO es NAND/UBI. Ver `nand-flash.md`
- Switch: MT7530 (DSA) — 5 puertos GbE + puerto CPU interno
- RouterBOOT: **6.47.10 (v6)** → sysupgrade **PLAIN** (NO -v7, brick)

## Mapeo de puertos (nombres kernel, DTS de OpenWrt/RiverOS)

| Nombre DTS | Puerto fisico | Uso |
|---|---|---|
| wan | ether1 | WAN / netboot (RouterBOOT solo usa ether1) |
| lan2..lan5 | ether2..ether5 | LAN (br-lan) |
| eth0 | (cpu port MT7530) | interno, oculto |

IPs vigentes: RiverOS en NAND/RAM -> lan 192.168.10.1 (br-lan, lan2-5),
wan 192.168.88.3 (ether1). OpenWrt 22.03.3 de rescate -> lan 192.168.1.1,
wan por DHCP (192.168.88.50-100). Con el cable en ether1 (wan) el firewall de
OpenWrt RECHAZA ssh; para ssh, cable a ether2.
`rename-ports` (START=08) solo renombra a ethX si la UCI NO usa wan/lan2-5.

Rename en boot: `rename-ports` (START=08, antes de network START=20).
PITFALL: renombrar en vivo con netifd corriendo tira la IP — usar UCI+init
y tener IP de respaldo 192.168.10.1/24 en otro puerto antes de tocar.

## Verificacion en el router (kernel-propio)

```sh
ip -br link
cat /proc/mtd          # particiones NAND
ubinfo -a              # UBI volumes
dmesg | grep -Ei 'dsa|mt7530|mt7621|nand|ubi'
ethtool eth0           # verificar cada puerto con cable
```

## MAC

La MAC del dispositivo NO debe usarse como identificador publico en docs.
Para netboot (dhcp-host) se configura en el host de recuperacion, no en el repo.
