{
  description = "charybdis: whole-project C/C++ to regular C for Scylla";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/e7a3ca8092b61ff85b6a45bf863ea2b2d6a661b3";

  outputs =
    { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      # Every tool version below is pinned by flake.lock: rustc, clippy,
      # rustfmt, cargo-llvm-cov, clang and z3 all come from one nixpkgs rev.
      llvm = pkgs.rustc.llvmPackages;
      charybdis = pkgs.rustPlatform.buildRustPackage {
        pname = "charybdis";
        version = "0.1.0";
        src = pkgs.lib.cleanSource ./.;
        cargoLock.lockFile = ./Cargo.lock;
        nativeCheckInputs = [
          pkgs.clang
          pkgs.z3
        ];
      };
    in
    {
      packages.${system}.default = charybdis;

      checks.${system}.build = charybdis;

      devShells.${system}.default = pkgs.mkShell {
        packages = [
          pkgs.cargo
          pkgs.rustc
          pkgs.clippy
          pkgs.rustfmt
          pkgs.cargo-llvm-cov
          pkgs.clang
          pkgs.z3
          pkgs.jq
        ];
        # cargo-llvm-cov needs the llvm tools that match rustc's LLVM.
        LLVM_COV = "${llvm.llvm}/bin/llvm-cov";
        LLVM_PROFDATA = "${llvm.llvm}/bin/llvm-profdata";
      };

      formatter.${system} = pkgs.nixfmt-rfc-style;
    };
}
