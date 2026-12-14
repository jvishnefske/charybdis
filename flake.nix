{
  description = "charybdis: whole-project C to regular C for Scylla";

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
    # Real multi-file projects for the project ledger (not vendored).
    bzip2-src = {
      url = "https://sourceware.org/pub/bzip2/bzip2-1.0.8.tar.gz";
      flake = false;
    };
    zlib-src = {
      url = "github:madler/zlib/v1.3.2";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      scylla,
      c-testsuite,
      bzip2-src,
      zlib-src,
    }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      # Every tool version below is pinned by flake.lock: rustc, clippy,
      # rustfmt, cargo-llvm-cov, clang and shellcheck all come from one nixpkgs
      # rev.
      llvm = pkgs.rustc.llvmPackages;
      # The C++ track's rewriter (tools/cxx-regularize), a clang LibTooling
      # program built against the binary-cached llvmPackages_21.
      cxxRegularize = import ./nix/cxx-regularize.nix { inherit pkgs; };
      cxxRegularizeBin = "${cxxRegularize}/bin/cxx-regularize";
      charybdis = pkgs.rustPlatform.buildRustPackage {
        pname = "charybdis";
        version = "0.1.0";
        src = pkgs.lib.cleanSource ./.;
        cargoLock.lockFile = ./Cargo.lock;
        nativeCheckInputs = [
          pkgs.clang
        ];
        # The rewriting tool's tests (crates/charybdis-cxx/tests) run it.
        env.CHARYBDIS_CXX_REGULARIZE = cxxRegularizeBin;
        env.C_TESTSUITE = "${c-testsuite}/tests/single-exec";
        env.BZIP2_SRC = "${bzip2-src}";
        env.ZLIB_SRC = "${zlib-src}";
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
        pkgs.shellcheck
        # clang-format and clang-tidy for tools/cxx-regularize, from the
        # LLVM release the tool is built against.
        pkgs.llvmPackages_21.clang-tools
        cxxRegularize
      ];
      shellEnv = {
        # cargo-llvm-cov needs the llvm tools that match rustc's LLVM.
        LLVM_COV = "${llvm.llvm}/bin/llvm-cov";
        LLVM_PROFDATA = "${llvm.llvm}/bin/llvm-profdata";
        C_TESTSUITE = "${c-testsuite}/tests/single-exec";
        BZIP2_SRC = "${bzip2-src}";
        ZLIB_SRC = "${zlib-src}";
        CHARYBDIS_CXX_REGULARIZE = cxxRegularizeBin;
      };
    in
    {
      packages.${system} = {
        default = charybdis;
        scylla = scyllaPkg;
        cxx-regularize = cxxRegularize;
      };

      checks.${system} = {
        build = charybdis;
        cxx-regularize = cxxRegularize;
      };

      devShells.${system} = {
        # Fast shell: everything except Scylla. CI gates run here.
        default = pkgs.mkShell (shellEnv // { packages = devPackages; });
        # Building tools/cxx-regularize by hand (cmake -G Ninja, see
        # scripts/cxx-tool-lint.sh): its compiler, LLVM and clang libraries,
        # clang-format and clang-tidy.
        cxx-regularize = cxxRegularize.overrideAttrs (old: {
          nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.llvmPackages_21.clang-tools ];
        });
        # Full shell: adds the Scylla executable for the end-to-end ledger.
        e2e = pkgs.mkShell (
          shellEnv
          // {
            packages = devPackages ++ [ scyllaPkg ];
            # Makes the ledger tests run the Scylla and Rust stages too.
            CHARYBDIS_E2E = "1";
          }
        );
      };

      formatter.${system} = pkgs.nixfmt-rfc-style;
    };
}
