# cxx-regularize: the clang LibTooling rewriter (tools/cxx-regularize).
# Built against the binary-cached llvmPackages_21 of the flake's nixpkgs; the
# compiler that builds it (the wrapped clang++ of the same release) also
# supplies the include directories and resource directory the tool parses
# with (see CMakeLists.txt).
{ pkgs }:
let
  l = pkgs.llvmPackages_21;
in
l.stdenv.mkDerivation {
  pname = "cxx-regularize";
  version = "0.1.0";
  # Only what the build reads: editing the pass tests does not rebuild it.
  src = pkgs.lib.fileset.toSource {
    root = ../tools/cxx-regularize;
    fileset = pkgs.lib.fileset.unions [
      ../tools/cxx-regularize/CMakeLists.txt
      ../tools/cxx-regularize/src
    ];
  };
  nativeBuildInputs = [
    pkgs.cmake
    pkgs.ninja
  ];
  buildInputs = [
    l.libclang.dev
    l.libllvm.dev
    l.libclang
    l.libllvm
  ];
  cmakeFlags = [ "-DCMAKE_BUILD_TYPE=Release" ];
  passthru = { inherit (l) clang-tools; };
  meta.mainProgram = "cxx-regularize";
}
