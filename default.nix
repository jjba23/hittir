# flit -- a launcher overlay for GTK4 Wayland shells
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
  wayland,
}:

rustPlatform.buildRustPackage (finalAttrs: {
  pname = "flit";
  version = "0.2.0";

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

    install -Dm644 README.org $out/share/doc/flit/README.org
    install -Dm644 LICENSE $out/share/licenses/flit/LICENSE

    runHook postInstall
  '';

  meta = with lib; {
    description = "A GTK4 Wayland launcher overlay, split out of WheLK";
    homepage = "https://github.com/jjba23/flit";
    license = licenses.mit;
    platforms = platforms.linux;
  };
})
