# RiverOS — Makefile del repositorio
# Build del kernel: core/scripts/build-kernel.sh (ver core/docs/toolchain.md)
# Verificacion del config: core/scripts/check-config.sh
#
# Uso: make check [ARBOL=...]   (default /home/proyectos/openwrt; p.ej.
#      make check ARBOL=/root/ow-build)

ARBOL ?= /home/proyectos/openwrt
CFG   ?= $(ARBOL)/build_dir/target-mipsel_24kc_musl/linux-ramips_mt7621/linux-6.12.94/.config

.PHONY: help check build

help:
	@echo "RiverOS"
	@echo "  make check   -> verifica el .config del kernel (check-config.sh)"
	@echo "  make build   -> compila el kernel (build-kernel.sh)"
	@echo "  Ver core/docs/toolchain.md"

check:
	core/scripts/check-config.sh "$(CFG)"

build:
	core/scripts/build-kernel.sh /home/proyectos/openwrt
