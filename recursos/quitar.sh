# Deja el sistema como estaba antes de instalar el servicio de NeoLuz.
umask 022
systemctl disable --now neoluz.socket
systemctl stop neoluz.service
rm -f /etc/systemd/system/neoluz.socket /etc/systemd/system/neoluz.service /etc/udev/rules.d/70-neoluz.rules
rm -rf /usr/local/lib/neoluz
systemctl daemon-reload
find /dev -maxdepth 1 -name 'hidraw*' -group neoluz -exec chown root:root {} + -exec chmod 600 {} +
find /dev/input -maxdepth 1 -name 'event*' -group neoluz -exec chown root:root {} + -exec chmod 660 {} + -exec chgrp input {} +
udevadm control --reload
userdel neoluz
[ ! -e /usr/local/lib/neoluz/neoluz ] && [ ! -e /etc/systemd/system/neoluz.service ]
