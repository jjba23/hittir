#
# spec file for package hittir
#
# Copyright (c) 2026 SUSE LLC and contributors
#
# All modifications and additions to the file contributed by third parties
# remain the property of their copyright owners, unless otherwise agreed
# upon. The license for this file, and modifications and additions to the
# file, is the same license as for the pristine package itself (unless the
# license for the pristine package is not an Open Source License, in which
# case the license is the MIT License). An "Open Source License" is a
# license that conforms to the Open Source Definition (Version 1.9)
# published by the Open Source Initiative.

# Please submit bugfixes or comments via http://bugs.opensuse.org/
#

Name:           hittir
Version:        0.8.6
Release:        0
Summary:        Searchable launcher for Wayland, written in Rust, GTK4 and GNU Guile Scheme
License:        MIT
URL:            https://github.com/jjba23/hittir
Source0:        %{name}-%{version}.tar.gz
BuildRequires:  cargo
BuildRequires:  gcc
BuildRequires:  pkgconfig
BuildRequires:  pkgconfig(gdk-pixbuf-2.0)
BuildRequires:  pkgconfig(glib-2.0)
BuildRequires:  pkgconfig(gtk4)
BuildRequires:  pkgconfig(gtk4-layer-shell-0)
BuildRequires:  pkgconfig(guile-3.0)
BuildRequires:  rust
# The shared libraries are rpm's to name: its ELF dependency generator
# writes the soname requires, and the package that provides one is called
# libgtk-4-1 on openSUSE and gtk4 on Fedora.  The two here are the
# runtime pieces that carry no soname.
Requires:       guile
Requires:       hicolor-icon-theme

%description
hittir puts one card where the pointer or the session points it and searches
applications, $PATH commands, windows, files, SSH hosts, web queries,
arithmetic and a session menu from a single field.

Its modes, ranking, placement and stylesheet are described in a GNU Guile
Scheme settings file that hittir evaluates itself with libguile, and a row runs
exactly the program the settings name.  It is a program, not a shell plugin: it
reads no snapshot, owns no bus name and needs no daemon behind it.  Clipboard
mode is delegated to cliphist and wl-clipboard and reports itself unavailable
when they are not installed.

%prep
%autosetup

%build
# rpm 4.20 and later extract into a per-package build directory and leave
# the working directory there; older versions leave it one level above.
[ -d %{name}-%{version} ] && cd %{name}-%{version} || true

# `cargo build' fetches crates.io, which an OBS build cannot reach: vendor the
# registry (the cargo_vendor service, or cargo vendor plus a .cargo/config.toml
# source replacement) and add --offline to this command and to %check.
cargo build --release --locked --bin hittir

%check
# rpm 4.20 and later extract into a per-package build directory and leave
# the working directory there; older versions leave it one level above.
[ -d %{name}-%{version} ] && cd %{name}-%{version} || true

# The tests find the source tree's scheme/ through the debug build's
# manifest directory; spell the path out for Guile as well, so the check
# does not depend on which profile the test binary was built with.
export GUILE_LOAD_PATH="$PWD/scheme${GUILE_LOAD_PATH:+:$GUILE_LOAD_PATH}"
cargo test --locked

%install
# rpm 4.20 and later extract into a per-package build directory and leave
# the working directory there; older versions leave it one level above.
[ -d %{name}-%{version} ] && cd %{name}-%{version} || true

# One installer for every recipe: scripts/install.sh stages the binary, the
# (hittir config) settings language, the README and the licence.
scripts/install.sh --prefix /usr --destdir %{buildroot} --no-build

%files
%license %{_datadir}/licenses/%{name}/LICENSE
%{_datadir}/doc/%{name}
%{_bindir}/hittir
%dir %{_datadir}/guile
%dir %{_datadir}/guile/site
%dir %{_datadir}/guile/site/3.0
%{_datadir}/guile/site/3.0/hittir

%changelog
* Mon Dec 07 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.8.6
- Pin Guix master, and keep the version badge in the release commit instead of the one after it.
* Wed Dec 02 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.8.5
- Builds against Guix master at ecbebf72; nothing else changed.
* Tue Dec 01 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.8.4
- The README is a front door now: it opens with a nine-second GIF of the card at
  work -- an application found, arithmetic answered, a web query offered, and a
  saved line of Scheme repainting the card while it is still open -- and then says
  what hittir is, who it is for, what it does at a glance, and how to get from a
  fresh install to a bound key in under a minute. A frequently-asked-questions
  section collects the answers people ask for first (Scheme? Guile? X11? Niri? a
  daemon?), the settings language is promoted to a feature of its own, the quick
  start begins with the starter file the launcher writes itself, and the sentence
  that claimed this repository had no CI pipeline is replaced by what actually
  happens: every pull request runs the suite through Byggsteg.
* Mon Nov 30 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.8.3
- The release logic is one ritual, the same in every project: `maak release' writes the copies, the notes, the commit, the tag, the push and the release on the forge.
* Mon Nov 30 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.8.2
- Continuous integration: every pull request now runs the suite on Byggsteg

* Mon Nov 30 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.8.1
- New upstream release: a cold Guile cache no longer writes compiler notes to
  stderr on first use
* Mon Nov 30 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.8.0
- New upstream release: one settings schema, measured card placement and a
  split Appearance/Behaviour library API
* Mon Nov 30 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.7.0
- New upstream release: composable Scheme settings, palettes, includes,
  placement, prefix map, limits, --check-config and --dump-default-config
* Mon Nov 30 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.6.4
- Every badge in badges/ is the crystal-glass set of ggg 2.4.0
* Sun Nov 29 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.6.3
- New upstream release: the container harness builds and installs the package
  on Void Linux with xbps-src, and checks the Debian package harder
* Sun Nov 29 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.6.2
- New upstream release: the packaging fixes the container runs turned up
- Find the source directory on rpm 4.20 and later, and give %check the source
  tree's scheme/ directory
- Name no libraries here: rpm's ELF generator writes the soname requires
* Sun Nov 29 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.6.1
- New upstream release: packaging for six distributions
- packaging/ carries the debhelper source package, the xbps-src template, the
  PKGBUILD and this spec, and all four stage the tree scripts/install.sh
  produces
- scripts/distro-build.sh builds each recipe in its distribution's container
* Sun Nov 29 2026 Josep Bigorra <jjbigorra@gmail.com> - 0.6.0
- Initial package: the launcher and the (hittir config) settings language,
  staged by scripts/install.sh
