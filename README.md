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

## Imagen v33 (vigente, 2026-12-25)

Bins versionados en `core/perfiles/v33/bin/` (ver `bin/SHA256`, `bin/BUILD.json`):
- `riveros-6.12.94-v33-initramfs-kernel.bin` 4 308 188 B sha256
  `710960a9…f734` — netboot/RAM (entry 0x80b71000, dtb=1)
- `riveros-6.12.94-v33-squashfs-sysupgrade.bin` 4 522 612 B sha256
  `6c46035d…685f` — PLAIN v6 (RouterBOOT 6.47.10; NUNCA `-v7`), 47 bloques
  kernel yaffs + 23 de squashfs = 70

Arranca **de NAND** y por **netboot**. Requisitos del kernel
(`make check` los valida): `CONFIG_SQUASHFS=y`, `CONFIG_JFFS2_FS=y`,
`CONFIG_OVERLAY_FS=y`. Con `OVERLAY_FS` ausente el equipo hace ping pero
`ssh` da REFUSED (sin overlay, `/etc` read-only y dropbear no crea host keys).

Red: lan br-lan 192.168.10.1 (lan2-5 = ether2-5), wan 192.168.88.3
(ether1). 192.168.88.0/24 queda para el loader netboot. SSH: dropbear con
`authorized_keys` (root sin password en initramfs); no hay firewall en la
imagen, asi que el ssh entra por wan y por lan.
Password dev del overlay: `rbadmin2026` (CAMBIAR en producción).

Instrucciones completas (restaurar en maquina nueva, compilar, flashear,
pitfalls): **`core/docs/restauracion-nueva-maquina.md`**; layout de flash y
hallazgos: `core/docs/nand-flash.md`.

## Estado

- [x] Kernel 6.12.94 propio arranca por netboot (RAM) y de NAND (squashfs)
- [x] Escritura de NAND desde initramfs documentada (dd al firmware desde
      offset 0) — `core/docs/nand-flash.md`
- [x] Netboot de recuperación: dnsmasq 2.91 + `bootp-dynamic` + runner
- [ ] Reducir firmware a lo mínimo (boot + ssh + ip + wan/lan + ping)
- [ ] Provisionar password/clave en primer arranque (no en el repo)

Build: `SKIP_PKG=1 core/scripts/build-kernel.sh <arbol-openwrt>`
(gate: entry 0x80b71000, dtb, tamaño < 6 987 776, `CONFIG_MT7621_WDT=y`).
