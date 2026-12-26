#!/bin/sh
# REBOOT ALPINE — reinicia el servidor realmente (desde /system/scripts, ▶ Ejecutar)
# ⚠️ Desconecta TODOS los clientes (PPP + hotspot) y el panel.
# El sistema vuelve solo al boot (Risp-red.start levanta interfaces + Risp + pppoe-server).
logger -t Risp "REBOOT solicitado desde el panel (system/scripts)"
echo "[Risp-reboot] $(date -Is) REINICIANDO ALPINE..." >> /var/log/Risp-reboot.log
sync
sleep 1
reboot
