# Dev shell and package for the utterance backend (Rust) + Angular frontend.
# Enter the shell with: nix develop
# Build and run the server with: nix run
#
# Pure-Rust deps throughout — the DSP core is hand-written and the WAV codec is
# `hound`, so there is no native audio library to link against.
{
  description = "utterance — derive music from the structure of a voice";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  # The dependencies, compiled once per Cargo.lock.
  inputs.crane.url = "github:ipetkov/crane";

  outputs = { self, nixpkgs, crane }:
    let
      systems = [ "aarch64-darwin" "x86_64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (s: f nixpkgs.legacyPackages.${s});
      lib = nixpkgs.lib;

      # What the build is allowed to see.
      #
      # Listed rather than excluded, so a new directory has to be added on
      # purpose before it can reach the store. `data/` is the reason: it holds
      # real recordings of a real voice, and the nix store is world-readable and
      # effectively permanent. A gitignore-style filter that admitted everything
      # by default would put them there quietly, and there is no taking that
      # back.
      src = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [
          ./Cargo.toml
          ./Cargo.lock
          ./src
          ./tests
          # `tests/ci_parity.rs` reads these, and `doCheck` below runs it: CI
          # must run the gate's list, and compile with the image's Rust.
          ./gate.json
          ./.github
          ./Dockerfile
          ./utterance-analysis
          ./utterance-hearing
          ./utterance-mapping
          ./utterance-realisation
        ];
      };
    in {
      packages = forAll (pkgs:
        let
          craneLib = crane.mkLib pkgs;
          common = {
            pname = "utterance";
            version = "0.1.0";
            inherit src;
            strictDeps = true;
            cargoExtraArgs = "--locked --workspace";
          };
          # Only the manifests and Cargo.lock reach this (crane stubs the sources), so
          # a change to the code compiles this repository's crates and no others. Built,
          # not also `cargo check`ed: nothing here reads a check's output.
          dependencies = craneLib.buildDepsOnly (common // { cargoCheckCommand = "true"; });
        in {
          default = craneLib.buildPackage (common // {
            cargoArtifacts = dependencies;

            # **The build runs the tests**, which is most of why this exists. A
            # nix build compiles and runs entirely inside /nix/store, so it needs
            # nothing from the shared cargo target directory: a way to build, run
            # *and* check the code from the committed tree alone.
            doCheck = true;

            meta = {
              description = "Derive music from the structure of a voice";
              mainProgram = "utterance";
            };
          });
        });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          # Playwright's browsers come from the lock, not ~/Library/Caches: the
          # driver's version must match @playwright/test's (tables/deps.dhall).
          PLAYWRIGHT_BROWSERS_PATH = pkgs.playwright-driver.browsers;
          PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS = "1";
          packages = [
            pkgs.cargo
            pkgs.rustc
            pkgs.rust-analyzer
            pkgs.rustfmt
            pkgs.clippy
            pkgs.nodejs_24 # the Angular frontend (frontend/)
            pkgs.pnpm # the frontend's installer; node ships npm too, ignore it

            # scripts/coverage.sh. Not in the gate — a coverage threshold
            # measures how much code a test touched, not whether it would notice
            # the code being wrong, and gating on it rewards tests that execute
            # rather than assert. It is here to be run when the question comes
            # up, and to be reproducible when it is.
            pkgs.cargo-llvm-cov
            # llvm-profdata must match the LLVM rustc was built against or it
            # cannot read the .profraw files. Pinned to the major rather than
            # `pkgs.llvm`, which floats independently of the toolchain.
            pkgs.llvmPackages_21.llvm
          ];
        };
      });
    };
}
