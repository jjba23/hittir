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
;;    #:icon-font #f)
;;
;; Every keyword has the same name and default the Rust type has, so a field a
;; settings file omits is the field `LauncherStyle::default` would have
;; produced; `#f' means "unset" for a value the launcher inherits from its
;; font, its GTK theme or its own sheet.
;;
;; `(hittir-style->alist)' is the whole contract: no field is added in Rust that
;; a settings file cannot name, and an option this page does not know is still
;; accepted (`#:allow-other-keys') so a newer file loads on an older program
;; instead of raising.
(define-module (hittir config)
  #:export (hittir!
            hittir-style->alist
            hittir-default-mode
            hittir-reset!))

;; The style the current settings file described, and the mode the card opens
;; in when nobody asked for one.
(define *style* #f)
(define *default-mode* 'app)

;; One configured card.  The geometry keys are `LauncherSettings', the palette
;; and material keys are `LauncherStyle', and `default-mode' is the mode the
;; launcher opens in when the shell sends no argument.
(define* (hittir! #:key
                (width 660)
                (height 640)
                (icon-size 24)
                (font-scale 100)
                (default-mode 'app)
                (foreground #f)
                (background #f)
                (accent #f)
                (border-color #f)
                (radius 0)
                (opacity 1)
                (blur 0)
                (shine 0)
                (reflection 0)
                (flare 0)
                (font #f)
                (font-size #f)
                (icon-font #f)
                (css #f)
                #:allow-other-keys)
  (set! *default-mode* default-mode)
  (set! *style*
        (list (cons 'width width)
              (cons 'height height)
              (cons 'icon-size icon-size)
              (cons 'font-scale font-scale)
              (cons 'default-mode default-mode)
              (cons 'foreground foreground)
              (cons 'background background)
              (cons 'accent accent)
              (cons 'border-color border-color)
              (cons 'radius radius)
              (cons 'opacity opacity)
              (cons 'blur blur)
              (cons 'shine shine)
              (cons 'reflection reflection)
              (cons 'flare flare)
              (cons 'font font)
              (cons 'font-size font-size)
              (cons 'icon-font icon-font)
              (cons 'css css)))
  *style*)

;; What the Rust reader asks for.  A settings file that says nothing gets the
;; card `hittir' draws before it is told anything else.
(define (hittir-style->alist)
  (or *style* (hittir!)))

;; The mode the launcher opens in, as a string the key map knows.  A file that
;; names none keeps the symbol `app' this module starts with.
(define (hittir-default-mode)
  (if (symbol? *default-mode*)
      (symbol->string *default-mode*)
      *default-mode*))

;; Forget the style the previous settings file described.  The Rust reader calls
;; this before it evaluates a file, so a save that removes every key yields the
;; defaults instead of the card of the file before it.
(define (hittir-reset!)
  (set! *style* #f)
  (set! *default-mode* 'app)
  #f)
