;; whelk-launcher -- a launcher overlay for GTK4 Wayland shells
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
             (gnu packages pkg-config))

(define %source-dir
  (dirname (current-filename)))

(define-public whelk-launcher
  (package
    (name "whelk-launcher")
    (version "0.1.0")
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
               (install-file "README.org"
                             (string-append out "/share/doc/whelk-launcher"))
               (install-file "LICENSE"
                             (string-append out "/share/licenses/whelk-launcher"))))))))
    (native-inputs (list pkg-config))
    (inputs
     (append
      (cargo-inputs-from-lockfile "Cargo.lock")
      (list gtk gtk4-layer-shell gdk-pixbuf wayland)))
    (home-page "https://github.com/jjba23/whelk-launcher")
    (synopsis "GTK4 Wayland launcher overlay")
    (description
     "Whelk-launcher owns the searchable launcher card, its modes and key map,
application, command, window and file data, fuzzy ranking, calculator and
geometry.  It is a library: a host supplies clipboard history, the focused
application's menus and a stylesheet.")
    (license license:expat)))

whelk-launcher
