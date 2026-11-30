;; hittir -- a launcher overlay for GTK4 Wayland shells
;;
;; SPDX-License-Identifier: MIT
;; Copyright © Josep Bigorra <jjbigorra@gmail.com>

;; The launcher's own settings language.
;;
;; A launcher program reads its own configuration; it does not ask a shell to
;; evaluate one for it.  A settings file is Scheme that imports this module and
;; says what the card is:
;;
;;   (use-modules (hittir config))
;;
;;   (hittir!
;;    #:width 660
;;    #:height 640
;;    #:icon-size 24
;;    #:font-scale 100
;;    #:default-mode 'app
;;    #:foreground "#e6e8ef"
;;    #:background "rgba(18, 20, 26, 0.94)"
;;    #:accent "#7aa2f7"
;;    #:border-color "rgba(122, 162, 247, 0.28)"
;;    #:radius 16
;;    #:opacity 0.94
;;    #:blur 0
;;    #:shine 0
;;    #:reflection 0
;;    #:flare 0
;;    #:font #f
;;    #:font-size #f
;;    #:icon-font #f
;;    #:anchor 'top
;;    #:margin 120
;;    #:result-limit 40
;;    #:app-limit 600
;;    #:web-search #f
;;    #:terminal #f
;;    #:prefixes #f)
;;
;; Every keyword has the same name and default the Rust type has, so a field a
;; settings file omits is the field `LauncherStyle::default` would have
;; produced; `#f' means "unset" for a value the launcher inherits from its
;; font, its GTK theme or its own sheet.
;;
;; Three things make this a language rather than a list of options:
;;
;;   * Calls compose.  Each `(hittir! ...)' sets the keys it names and leaves
;;     every other key as the previous call left it; the first call starts from
;;     the defaults above.  A settings file can therefore be a base call plus a
;;     palette plus one override, in whatever order reads best, and a fragment
;;     can be shared between files.
;;   * `(hittir-palette NAME)' and `#:palette NAME' carry eight complete
;;     palettes, so a theme is one word before it is overridden.
;;   * `(hittir-include "file.scm")' evaluates another file relative to the
;;     file that asks for it.  A file that includes itself, directly or through
;;     another file, raises instead of looping.
;;
;; A key this version does not know is not refused: the launcher loads a newer
;; settings file, and `hittir-diagnostics' -- which `hittir --check-config'
;; prints -- says which keys were ignored.  `(hittir-style->alist)' is the
;; whole contract: no field is added in Rust that a settings file cannot name.

(define-module (hittir config)
  #:use-module (ice-9 format)
  #:export (hittir!
            hittir-style->alist
            hittir-default-mode
            hittir-reset!
            hittir-diagnostics
            hittir-palette
            hittir-palettes
            hittir-include
            hittir-config-file!))

;; Every key this version reads, with the value `hittir-style->alist' answers
;; for a file that names none of them.  A key the table does not hold is
;; reported and dropped.
(define %defaults
  '((width . 660)
    (height . 640)
    (icon-size . 24)
    (font-scale . 100)
    (default-mode . app)
    (foreground . #f)
    (background . #f)
    (accent . #f)
    (border-color . #f)
    (radius . 0)
    (opacity . 1)
    (blur . 0)
    (shine . 0)
    (reflection . 0)
    (flare . 0)
    (font . #f)
    (font-size . #f)
    (icon-font . #f)
    (css . #f)
    (anchor . top)
    (margin . 120)
    (result-limit . 40)
    (app-limit . 600)
    (web-search . #f)
    (terminal . #f)
    (prefixes . #f)))

(define %known (map car %defaults))

;; The palettes are foreground, background, accent and border, the four values
;; every theme differs in; radius, material and geometry stay the card's own
;; choices.  The names are the ones people already know the schemes by.
(define %palettes
  '((nord
     (foreground . "#d8dee9")
     (background . "rgba(46, 52, 64, 0.96)")
     (accent . "#88c0d0")
     (border-color . "rgba(136, 192, 208, 0.32)"))
    (gruvbox-dark
     (foreground . "#ebdbb2")
     (background . "rgba(40, 40, 40, 0.96)")
     (accent . "#fabd2f")
     (border-color . "rgba(250, 189, 47, 0.32)"))
    (catppuccin-mocha
     (foreground . "#cdd6f4")
     (background . "rgba(30, 30, 46, 0.96)")
     (accent . "#cba6f7")
     (border-color . "rgba(203, 166, 247, 0.32)"))
    (tokyo-night
     (foreground . "#c0caf5")
     (background . "rgba(26, 27, 38, 0.96)")
     (accent . "#7aa2f7")
     (border-color . "rgba(122, 162, 247, 0.32)"))
    (rose-pine
     (foreground . "#e0def4")
     (background . "rgba(25, 23, 36, 0.96)")
     (accent . "#c4a7e7")
     (border-color . "rgba(196, 167, 231, 0.32)"))
    (dracula
     (foreground . "#f8f8f2")
     (background . "rgba(40, 42, 54, 0.96)")
     (accent . "#bd93f9")
     (border-color . "rgba(189, 147, 249, 0.32)"))
    (solarized-dark
     (foreground . "#839496")
     (background . "rgba(0, 43, 54, 0.96)")
     (accent . "#268bd2")
     (border-color . "rgba(38, 139, 210, 0.32)"))
    (solarized-light
     (foreground . "#586e75")
     (background . "rgba(253, 246, 227, 0.97)")
     (accent . "#268bd2")
     (border-color . "rgba(38, 139, 210, 0.40)"))))

;; The style the current settings file described, the findings collected while
;; reading it, the directory includes resolve against, and the files already
;; read -- a file that would be its own include raises instead of looping.
(define *style* #f)
(define *diagnostics* '())
(define *config-directory* #f)
(define *included* '())

;; Record one finding.  A finding is a line a person can read: severity, the
;; setting it is about, and what the launcher did instead.
(define (report! message)
  (set! *diagnostics* (cons message *diagnostics*))
  #f)

;; A palette as the alist the style uses, or #f when the name is unknown.
(define (palette-entries name)
  (let* ((symbol (cond ((symbol? name) name)
                       ((string? name) (string->symbol name))
                       (else #f)))
         (entry (and symbol (assq symbol %palettes))))
    (and entry (cdr entry))))

;; Overlay ADDITIONS on BASE, keeping BASE's order.  A key in ADDITIONS wins.
(define (overlay base additions)
  (let loop ((items base) (out '()))
    (if (null? items)
        (reverse out)
        (let* ((entry (car items))
               (found (assq (car entry) additions)))
          (loop (cdr items) (cons (or found entry) out))))))

;; The explicit `#:key value' pairs of a call, in the order they were written,
;; and the palette the call named (if any).  Unknown keys and malformed pairs
;; are reported, never raised: a settings file is loaded again on every save,
;; and one typo should not take the card away.
(define (parse-arguments arguments)
  (let loop ((rest arguments) (pairs '()) (palette #f))
    (cond
     ((null? rest)
      (values (reverse pairs) palette))
     ((eq? (car rest) #:allow-other-keys)
      (loop (cdr rest) pairs palette))
     ((eq? (car rest) #:palette)
      (let ((tail (cdr rest)))
        (if (or (null? tail) (keyword? (car tail)))
            (begin
              (report! "error: #:palette needs a palette name; it is ignored")
              (loop (cdr rest) pairs palette))
            (loop (cddr rest) pairs (car tail)))))
     ((keyword? (car rest))
      (let ((key (keyword->symbol (car rest)))
            (tail (cdr rest)))
        (if (or (null? tail) (keyword? (car tail)))
            (begin
              (report! (format #f "error: #:~a needs a value; it is ignored" key))
              (loop (cdr rest) pairs palette))
            (begin
              (unless (memq key %known)
                (report! (format #f
                                 "warning: #:~a is not a setting this version reads; it is ignored"
                                 key)))
              (loop (cddr rest)
                    (if (memq key %known) (cons (cons key (car tail)) pairs) pairs)
                    palette)))))
     (else
      (report! (format #f "warning: ~a is not a #:key value pair; it is ignored"
                       (car rest)))
      (loop (cdr rest) pairs palette)))))

;; One configured card.  The geometry keys are `LauncherSettings', the palette
;; and material keys are `LauncherStyle', and `default-mode' is the mode the
;; launcher opens in when the shell sends no argument.  Repeated calls compose.
(define (hittir! . arguments)
  (call-with-values (lambda () (parse-arguments arguments))
    (lambda (pairs palette)
      (let* ((palette-pairs
              (cond ((not palette) '())
                    ((palette-entries palette) => identity)
                    (else
                     (report! (format #f
                                      "error: #:palette ~a is not one of ~a; it is ignored"
                                      palette (hittir-palettes)))
                     '())))
             ;; Overlay looks a key up from the front, so the explicit pairs
             ;; are reversed (the last one a call names wins) and put before the
             ;; palette, which is what an explicit key overrides.
             (style (overlay (or *style* %defaults)
                             (append (reverse pairs) palette-pairs))))
        (set! *style* style)
        style))))

;; What the Rust reader asks for.  A settings file that says nothing gets the
;; card `hittir' draws before it is told anything else.
(define (hittir-style->alist)
  (or *style* %defaults))

;; The mode the launcher opens in, as a string the key map knows.  A file that
;; names none keeps the symbol `app' this module starts with.
(define (hittir-default-mode)
  (let ((mode (assq-ref (hittir-style->alist) 'default-mode)))
    (cond ((symbol? mode) (symbol->string mode))
          ((string? mode) mode)
          (else "app"))))

;; Every finding of the current settings file, oldest first.  `hittir
;; --check-config' prints these and fails when there is one.
(define (hittir-diagnostics)
  (reverse *diagnostics*))

;; The palette NAME as a keyword list, for a file that wants to compose it by
;; hand:
;;
;;   (apply hittir! (append (hittir-palette 'nord) (list #:radius 20)))
;;
(define (hittir-palette name)
  (let ((entries (palette-entries name)))
    (unless entries
      (error "hittir-palette: unknown palette" name))
    ;; A flat `#:key value' list, which is what `apply' wants.
    (apply append
           (map (lambda (entry)
                  (list (symbol->keyword (car entry)) (cdr entry)))
                entries))))

;; The palette names, in the order this module documents them.
(define (hittir-palettes)
  (map car %palettes))

;; A path as the filesystem spells it, or the path as given when it cannot be
;; resolved (a symlink loop, a vanished file).
(define (canonical file)
  (catch #t (lambda () (canonicalize-path file)) (lambda _ file)))

;; ITEMS without ITEM, by `equal?'.  A file is on the include stack only while
;; it is being read, so the same fragment may be included twice from two
;; places, and only a file that is its own ancestor is a cycle.
(define (without item items)
  (cond ((null? items) '())
        ((equal? item (car items)) (without item (cdr items)))
        (else (cons (car items) (without item (cdr items))))))

;; The file about to be read, and the files it included.  The Rust reader calls
;; this before it evaluates a settings file so a relative `hittir-include'
;; resolves against the file that asks, not the directory `hittir' was started
;; in.
(define (hittir-config-file! path)
  (set! *config-directory* (and (string? path) (dirname path)))
  (set! *included* (if (string? path) (list (canonical path)) '()))
  #f)

;; Read and evaluate every form in FILE -- not Scheme's `load', whose compiled
;; copy and one-second timestamp are the wrong trade for a file that is edited
;; in place.  The forms are evaluated in the module that asked for the include,
;; so an included fragment sees the same bindings its includer does.
(define (hittir-include path)
  (unless (string? path)
    (error "hittir-include: expected a path string" path))
  (let* ((base (or *config-directory* (getcwd)))
         (file (if (absolute-file-name? path) path (in-vicinity base path))))
    (unless (file-exists? file)
      (error "hittir-include: no such settings file" file))
    (let ((file (canonical file)))
      (when (member file *included*)
        (error "hittir-include: this file is already being read" file))
      (set! *included* (cons file *included*))
      (let ((module (current-module))
            (previous *config-directory*))
        (dynamic-wind
          (lambda () (set! *config-directory* (dirname file)))
          (lambda ()
            (call-with-input-file file
              (lambda (port)
                (let loop ((form (read port)))
                  (unless (eof-object? form)
                    (eval form module)
                    (loop (read port)))))))
          (lambda ()
            (set! *config-directory* previous)
            (set! *included* (without file *included*)))))))
  #f)

;; Forget the style the previous settings file described.  The Rust reader calls
;; this before it evaluates a file, so a save that removes every key yields the
;; defaults instead of the card of the file before it.
(define (hittir-reset!)
  (set! *style* #f)
  (set! *diagnostics* '())
  (set! *config-directory* #f)
  (set! *included* '())
  #f)
