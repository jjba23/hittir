# hittir -- a launcher overlay for GTK4 Wayland shells
#
# SPDX-License-Identifier: MIT
# Copyright © Josep Bigorra <jjbigorra@gmail.com>

{
  lib,
  rustPlatform,
  pkg-config,
  gtk4,
  gtk4-layer-shell,
  gdk-pixbuf,
  guile,
  wayland,
}:

rustPlatform.buildRustPackage (finalAttrs: {
  pname = "hittir";
  version = "0.8.3";

  src = lib.cleanSourceWith {
    src = ./.;
    filter =
      path: type:
      let
        base = baseNameOf (toString path);
      in
      !(builtins.elem (toString path) [ (toString ./target) ])
      && !(builtins.elem base [ "result" "dist" ".direnv" ])
      && lib.cleanSourceFilter path type;
  };

  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [ pkg-config ];
  buildInputs = [
    gtk4
    gtk4-layer-shell
    gdk-pixbuf
    guile
    wayland
  ];

  doCheck = true;

  checkPhase = ''
    runHook preCheck

    export HOME=$TMPDIR
    export XDG_RUNTIME_DIR=$TMPDIR

    cargo test --locked

    runHook postCheck
  '';

  installPhase = ''
    runHook preInstall

    install -Dm755 target/release/hittir $out/bin/hittir
    # The settings language lives where Guile looks for it: the launcher puts
    # its own prefix's share/guile/site/3.0 on %load-path, so (hittir config)
    # is found without the user setting HITTIR_SCHEME_DIR.
    install -d $out/share/guile/site/3.0
    cp -R $src/scheme/hittir $out/share/guile/site/3.0/hittir
    install -Dm644 README.org $out/share/doc/hittir/README.org
    # README.org links the banner, badges and comparison; keep them beside it.
    cp -R docs $out/share/doc/hittir/docs
    cp -R badges $out/share/doc/hittir/badges
    install -Dm644 LICENSE $out/share/licenses/hittir/LICENSE

    runHook postInstall
  '';

  meta = with lib; {
    description = "A searchable GTK4 layer-shell launcher for Wayland sessions, configured in GNU Guile Scheme";
    homepage = "https://github.com/jjba23/hittir";
    license = licenses.mit;
    platforms = platforms.linux;
    mainProgram = "hittir";
  };
})
