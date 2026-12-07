# Packages a binary already built and staged by dist/stage.sh; see dist/package/rpm.sh
%global debug_package %{nil}
%global __strip /bin/true

Name:       michi-editor
Version:    %{pkgversion}
Release:    1
Summary:    Plain-text editor for configuration files and Markdown
License:    MIT
URL:        https://github.com/michilinux/michi-editor
BuildArch:  x86_64
AutoReqProv: no
Requires:   libwayland-client, libxkbcommon, libxkbcommon-x11, libX11, libX11-xcb, libxcb, libXcursor, libXi, fontconfig, xdg-desktop-portal, hicolor-icon-theme

%description
A light, fast plain-text editor for configuration files (INI/CONF, TOML, JSON, YAML)
and Markdown, themed with Michi Carbonfox. It draws on the CPU and needs no GPU
drivers.

%install
mkdir -p %{buildroot}
cp -a %{stagedir}/. %{buildroot}/

%files
/usr/bin/michi-editor
/usr/share/applications/io.github.michilinux.MichiEditor.desktop
/usr/share/metainfo/io.github.michilinux.MichiEditor.metainfo.xml
/usr/share/icons/hicolor/scalable/apps/io.github.michilinux.MichiEditor.svg
/usr/share/icons/hicolor/symbolic/apps/io.github.michilinux.MichiEditor-symbolic.svg
/usr/share/licenses/michi-editor/LICENSE
/usr/share/doc/michi-editor/README.md
