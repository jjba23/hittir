;; flit -- a launcher overlay for GTK4 Wayland shells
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

(define-public flit
  (package
    (name "flit")
    (version "0.4.0")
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
               (install-file "target/release/flit"
                             (string-append out "/bin"))
               (install-file "scheme/flit/config.scm"
                             (string-append out
                                            "/share/guile/site/3.0/flit"))
               (install-file "README.org"
                             (string-append out "/share/doc/flit"))
               (install-file "LICENSE"
                             (string-append out "/share/licenses/flit"))))))))
    (native-inputs (list guile-3.0 pkg-config))
    (inputs
     (append
      (cargo-inputs-from-lockfile "Cargo.lock")
      (list gtk gtk4-layer-shell gdk-pixbuf guile-3.0 wayland)))
    (home-page "https://github.com/jjba23/flit")
    (synopsis "GTK4 Wayland launcher program")
    (description
     "Flit owns the searchable launcher card, its modes and key map,
application, command, window and file data, fuzzy ranking, calculator and
geometry.  It runs as a program the shell starts beside its control socket, and
is also a library: a host supplies clipboard history, the focused application's
menus and a stylesheet.")
    (license license:expat)))

flit
