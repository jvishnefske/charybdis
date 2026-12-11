{
  description = "charybdis: whole-project C/C++ to regular C for Scylla";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/e7a3ca8092b61ff85b6a45bf863ea2b2d6a661b3";
    # Scylla keeps its own lock (nixpkgs, KaRaMeL, rust-overlay): the
    # OCaml 5.0 + clangml + LLVM 15 combination is fragile, so nothing here
    # follows our nixpkgs.
    scylla.url = "github:AeneasVerif/scylla/416af8c6e3d237db3b93d446957537daf3841fde";
    # Per-construct corpus for the differential ledger (not vendored).
    c-testsuite = {
      url = "github:c-testsuite/c-testsuite/5c7275656d751de0e68b2d340a95b5681858ed07";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      scylla,
      c-testsuite,
    }:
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
        env.C_TESTSUITE = "${c-testsuite}/tests/single-exec";
      };
      scyllaPkg = import ./nix/scylla.nix {
        inherit pkgs;
        scylla-src = scylla;
        scyllaShell = scylla.devShells.${system}.default;
      };
      devPackages = [
        pkgs.cargo
        pkgs.rustc
        pkgs.clippy
        pkgs.rustfmt
        pkgs.cargo-llvm-cov
        pkgs.clang
        pkgs.z3
        pkgs.jq
      ];
      shellEnv = {
        # cargo-llvm-cov needs the llvm tools that match rustc's LLVM.
        LLVM_COV = "${llvm.llvm}/bin/llvm-cov";
        LLVM_PROFDATA = "${llvm.llvm}/bin/llvm-profdata";
        C_TESTSUITE = "${c-testsuite}/tests/single-exec";
      };
    in
    {
      packages.${system} = {
        default = charybdis;
        scylla = scyllaPkg;
      };

      checks.${system}.build = charybdis;

      devShells.${system} = {
        # Fast shell: everything except Scylla. CI gates run here.
        default = pkgs.mkShell (shellEnv // { packages = devPackages; });
        # Full shell: adds the Scylla executable for the end-to-end ledger.
        e2e = pkgs.mkShell (
          shellEnv
          // {
            packages = devPackages ++ [ scyllaPkg ];
            SCYLLA_RS = "${scyllaPkg}/share/scylla/rs";
            # Makes the ledger tests run the Scylla and Rust stages too.
            CHARYBDIS_E2E = "1";
          }
        );
      };

      formatter.${system} = pkgs.nixfmt-rfc-style;
    };
}
