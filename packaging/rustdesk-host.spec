# Keep the already stripped binaries identical to the updater payload.
%global __os_install_post %{nil}
%global source_date_epoch_from_changelog 0
%global debug_package %{nil}
%global _build_id_links none
%global __provides_exclude_from ^/usr/lib/rustdesk-host/.*$
Name: rustdesk-host
Version: %{host_version}
Release: %{host_revision}
Summary: RustDesk incoming-only remote desktop host
License: AGPL-3.0-only
URL: https://github.com/KevinKickass/rustdesk-host
ExclusiveArch: x86_64
Conflicts: rustdesk
Requires: systemd
Recommends: libxdo

%description
RustDesk Host system service and desktop settings window.

%install
mkdir -p "%{buildroot}"
cp -a "$HOST_STAGE/." "%{buildroot}/"

%post
if [ "$1" = 1 ]; then
    systemctl enable rustdesk-host.service
fi
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload
    if [ "$1" = 1 ]; then systemctl start rustdesk-host.service; fi
fi

%preun
if [ "$1" = 0 ]; then
    if [ -d /run/systemd/system ]; then systemctl stop rustdesk-host.service; fi
    systemctl disable rustdesk-host.service
fi

%postun
if [ -d /run/systemd/system ]; then systemctl daemon-reload; fi

%files
/usr/lib/rustdesk-host
/usr/bin/rustdesk-host
/usr/lib/systemd/system/rustdesk-host.service
/usr/share/applications/rustdesk-host.desktop
/usr/share/icons/hicolor/128x128/apps/rustdesk-host.png
%license /usr/share/doc/rustdesk-host/copyright
