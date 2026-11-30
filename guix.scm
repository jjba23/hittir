;; hittir -- a launcher overlay for GTK4 Wayland shells
;;
;; SPDX-License-Identifier: MIT
;; Copyright © Josep Bigorra <jjbigorra@gmail.com>

(use-modules (guix packages)
             (guix gexp)
             (guix git-download)
             (guix import crate)
             (guix build-system cargo)
             ((guix licenses)
              #:prefix license:)
             (gnu packages freedesktop)
             (gnu packages gtk)
             (gnu packages guile)
             (gnu packages pkg-config))

(define %source-dir
  (dirname (current-filename)))

(define-public hittir
  (package
    (name "hittir")
    (version "0.7.0")
    (source
     (local-file %source-dir
                 #:recursive? #t
                 #:select? (git-predicate %source-dir)))
    (build-system cargo-build-system)
    (arguments
     '(#:cargo-package-crates '()
       #:install-source? #f
       #:tests? #t
       #:phases
       (modify-phases %standard-phases
         (replace 'check
           (lambda* (#:key tests? #:allow-other-keys)
             (when tests?
               (setenv "HOME" (getcwd))
               (setenv "XDG_RUNTIME_DIR" (getcwd))
               (invoke "cargo" "test" "--locked"))))
         (replace 'install
           (lambda* (#:key outputs #:allow-other-keys)
             (let ((out (assoc-ref outputs "out")))
               (install-file "target/release/hittir"
                             (string-append out "/bin"))
               (install-file "scheme/hittir/config.scm"
                             (string-append out
                                            "/share/guile/site/3.0/hittir"))
               (install-file "README.org"
                             (string-append out "/share/doc/hittir"))
               ;; README.org links the banner, badges and comparison.
               (copy-recursively "docs"
                                 (string-append out "/share/doc/hittir/docs"))
               (copy-recursively "badges"
                                 (string-append out "/share/doc/hittir/badges"))
               (install-file "LICENSE"
                             (string-append out "/share/licenses/hittir"))))))))
    (native-inputs (list guile-3.0 pkg-config))
    (inputs
     (append
      (cargo-inputs-from-lockfile "Cargo.lock")
      (list gtk gtk4-layer-shell gdk-pixbuf guile-3.0 wayland)))
    (home-page "https://github.com/jjba23/hittir")
    (synopsis "Searchable GTK4 layer-shell launcher for Wayland, configured in Scheme")
    (description
     "Hittir draws one searchable card for applications, PATH commands, Niri
windows, files, SSH hosts, web queries, arithmetic, clipboard history and the
session menu.  It reads its own GNU Guile Scheme settings with libguile in its
own process, paints its own layer-shell surface, and starts the programs its
actions name.  It is also a library: a host supplies clipboard history, the
focused application's menus and a stylesheet.")
    (license license:expat)))

hittir
