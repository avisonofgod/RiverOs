# RiverOS

Sistema operativo embebido mínimo para hardware MikroTik RB750Gr3 (mmips /
MT7621), construido sobre un árbol OpenWrt propio (commit
`6bad5f205030b2c2636491f4eaf36c22f14a5d9b`, kernel 6.12.94).

## Estructura (vigente)

```
core/
  docs/         nand-flash.md, recovery-netboot.md, hardware-rb750gr3.md,
                security.md, kernel-build.md, architecture.md, ...
  perfiles/
    v33/        ARBOL.md (contrato del árbol), kernel.config, target.config,
                bin/{SHA256,BUILD.json}  <- binario FUNCIONAL de referencia
    risp/       configs del perfil Risp (BNG/PPPoE)
  scripts/      build-kernel.sh, checkout-riveros.sh, check-config.sh,
                reduce-config.sh, build-notify.sh
  configs/      configs base y referencias UCI
  artifacts/    BUILD-6c8492de…json (v33 funcional), BUILD-a3639153…json
                (rebuild con squashfs), BUILD-latest.json
targets/mips/
  common/, mt7621/, devices/mikrotik-rb750gr3/{config,files}
patches/kernel/ 0001-dsa-mt7530-select-regmap-mmio.patch, 0935-load-y-mt7621
docs/archive/   OBSOLETO: KERNELDESDE0 (sesiones E1/E2 con rootfs propio,
                kernel 5.10), rootfs-riveros-e2, scripts-e2, configs viejos,
                artifacts-obsoletos, target-test.config
```

## Imagen v33 (reconstruida 2026-12-25)

- `riveros-6.12.94-initramfs-kernel.bin` 4 270 252 B sha256
  `a3639153…490e40` — netboot/RAM (entry 0x80b71000, dtb=1)
- `openwrt-…-squashfs-sysupgrade.bin` 4 457 076 B sha256 `34903486…d6a6`
  — PLAIN v6 (RouterBOOT 6.47.10; NUNCA `-v7`), 46 bloques kernel yaffs +
  23 de squashfs
- Arranca **de NAND** (verificado: ping 192.168.88.3 tras reboot).
  Requiere `CONFIG_SQUASHFS=y` + `CONFIG_JFFS2_FS=y` en `v33/kernel.config`
  (sin ellos el kernel es solo-initramfs y no monta raíz desde flash).
- Red: lan br-lan 192.168.10.1 (lan2-5 = ether2-5), wan 192.168.88.3
  (ether1). 192.168.88.0/24 queda para el loader netboot.
- SSH: dropbear (`dropbear -s -g`: solo clave en modo NAND). Password dev
  del overlay `rbadmin2026` (CAMBIAR en producción).

## Estado

- [x] Kernel 6.12.94 propio arranca por netboot (RAM) y de NAND (squashfs)
- [x] Escritura de NAND desde initramfs documentada (dd al firmware desde
      offset 0) — `core/docs/nand-flash.md`
- [x] Netboot de recuperación: dnsmasq 2.91 + `bootp-dynamic` + runner
- [ ] Reducir firmware a lo mínimo (boot + ssh + ip + wan/lan + ping)
- [ ] Provisionar password/clave en primer arranque (no en el repo)

Build: `SKIP_PKG=1 core/scripts/build-kernel.sh <arbol-openwrt>`
(gate: entry 0x80b71000, dtb, tamaño < 6 987 776, `CONFIG_MT7621_WDT=y`).
