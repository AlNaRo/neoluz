# Instala el servicio de NeoLuz. Lo ejecuta pkexec, o sea, root, después de que el sistema te
# pida la contraseña. Recibe el programa por la entrada y los tres archivos como argumentos.
set -e
umask 022
case "$PKEXEC_UID" in ''|*[!0-9]*) echo "falta saber quién eres" >&2; exit 3;; esac
[ -d /run/systemd/system ] || exit 4

# Un usuario sin contraseña ni carpeta, solo para el servicio.
getent passwd neoluz >/dev/null || useradd --system --user-group --no-create-home --home-dir / --shell "$(command -v nologin || echo /bin/false)" neoluz

D=/usr/local/lib/neoluz
mkdir -p "$D" /etc/udev/rules.d
cat > "$D/neoluz.nuevo"
chmod 755 "$D/neoluz.nuevo"
mv -f "$D/neoluz.nuevo" "$D/neoluz"

printf '%s' "$1" > /etc/udev/rules.d/70-neoluz.rules
printf '%s' "$2" > /etc/systemd/system/neoluz.service
printf '%s' "$3" | sed "s/@USUARIO@/$PKEXEC_UID/" > /etc/systemd/system/neoluz.socket

udevadm control --reload
udevadm trigger --settle --subsystem-match=hidraw --subsystem-match=input

# El permiso de la 0.10.0 se queda pegado a los aparatos hasta desenchufarlos: se quita ahora.
find /dev -maxdepth 1 -name 'hidraw*' -group neoluz -exec setfacl -b {} + -exec chmod 660 {} + || true
find /dev/input -maxdepth 1 -name 'event*' -group neoluz -exec setfacl -b {} + -exec chmod 640 {} + || true

systemctl daemon-reload
systemctl stop neoluz.socket neoluz.service
systemctl enable neoluz.socket
systemctl start neoluz.socket
