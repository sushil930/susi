%global debug_package %{nil}
%global app_version %{?_version}%{!?_version:0.1.0}

Name:           susi
Version:        %{app_version}
Release:        1
Summary:        Lightweight GTK4 and libmpv video player

License:        All rights reserved
URL:            https://github.com/sushil930/susi
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  gcc
BuildRequires:  gtk4-devel >= 4.6
# cargo/rustc may come from either the distro package or rustup on PATH.
Requires:       (gtk4 >= 4.6 or libgtk-4-1 >= 4.6)
Requires:       (mpv-libs or libmpv2 or libmpv1)
Requires:       hicolor-icon-theme

%description
Susi is a lightweight GTK4 desktop video player powered by libmpv,
featuring audio track switching, embedded and external subtitles, gesture
controls, auto-hiding HUD, draggable Picture-in-Picture, playback speed
control, and resume position memory.

%prep
%setup -q

%build
cargo build --release --locked

%install
install -Dm 755 target/release/susi %{buildroot}%{_bindir}/susi
install -Dm 644 assets/org.susi.Player.desktop %{buildroot}%{_datadir}/applications/org.susi.Player.desktop
install -Dm 644 assets/icons/hicolor/scalable/apps/org.susi.Player.svg \
    %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/org.susi.Player.svg
install -Dm 644 assets/icons/hicolor/symbolic/apps/org.susi.Player-symbolic.svg \
    %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/org.susi.Player-symbolic.svg
for size in 16x16 24x24 32x32 48x48 64x64 128x128 256x256 512x512; do
    install -Dm 644 "assets/icons/hicolor/${size}/apps/org.susi.Player.png" \
        "%{buildroot}%{_datadir}/icons/hicolor/${size}/apps/org.susi.Player.png"
done

%post
if command -v gtk4-update-icon-cache >/dev/null 2>&1; then
    gtk4-update-icon-cache -f -t %{_datadir}/icons/hicolor >/dev/null 2>&1 || :
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q %{_datadir}/applications >/dev/null 2>&1 || :
fi

%postun
if command -v gtk4-update-icon-cache >/dev/null 2>&1; then
    gtk4-update-icon-cache -f -t %{_datadir}/icons/hicolor >/dev/null 2>&1 || :
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q %{_datadir}/applications >/dev/null 2>&1 || :
fi

%files
%{_bindir}/susi
%{_datadir}/applications/org.susi.Player.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.susi.Player.svg
%{_datadir}/icons/hicolor/symbolic/apps/org.susi.Player-symbolic.svg
%{_datadir}/icons/hicolor/*/apps/org.susi.Player.png

%changelog
* Thu Dec 17 2026 Sushil <sushil930@users.noreply.github.com> - 0.1.0-1
- Initial release of Susi GTK4 + libmpv video player
