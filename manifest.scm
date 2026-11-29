;; hittir -- a launcher overlay for GTK4 Wayland shells
;;
;; SPDX-License-Identifier: MIT

(use-modules (guix packages)
             (gnu)
             (gnu packages)
             (gnu packages freedesktop)
             (gnu packages glib)
             (gnu packages gtk)
             (gnu packages guile)
             (gnu packages pkg-config)
             (gnu packages rust)
             (gnu packages commencement))

(packages->manifest
 (list (list rust "out")
       (list rust "cargo")
       (list rust "tools")
       (list rust "rust-src")
       gcc-toolchain
       pkg-config
       wayland
       gtk
       gtk4-layer-shell
       gdk-pixbuf
       guile-3.0
       adwaita-icon-theme
       coreutils
       util-linux))
