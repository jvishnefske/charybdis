# Builds the Scylla executable out of Scylla's own flake dev shell, so the
# OCaml 5.0 / clangml / KaRaMeL / LLVM 15 combination is exactly the one
# Scylla's flake.lock pins. Scylla's flake only exports a dev shell; this
# derivation runs its `make build` inside the same inputs.
{
  pkgs,
  scylla-src,
  scyllaShell,
}:
pkgs.stdenv.mkDerivation {
  pname = "scylla";
  version = scylla-src.shortRev or "pinned";
  src = scylla-src;

  inherit (scyllaShell) buildInputs;
  nativeBuildInputs = scyllaShell.nativeBuildInputs ++ [ pkgs.makeWrapper ];
  dontUseCmakeConfigure = true;

  env.C_INCLUDE_PATH = scyllaShell.C_INCLUDE_PATH;

  buildPhase = ''
    runHook preBuild
    export HOME=$TMPDIR
    make lib/DataModel.ml CC=cc
    dune build bin/main.exe
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p $out/bin $out/share/scylla
    cp _build/default/bin/main.exe $out/bin/.scylla-unwrapped
    cp -r rs $out/share/scylla/rs
    makeWrapper $out/bin/.scylla-unwrapped $out/bin/scylla \
      --set-default C_INCLUDE_PATH "${scyllaShell.C_INCLUDE_PATH}"
    runHook postInstall
  '';
}
