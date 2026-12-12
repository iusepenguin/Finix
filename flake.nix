{
  description = "Finix — TUI dla powłoki fish";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    nixpkgs-stable.url = "github:NixOS/nixpkgs/nixos-25.11";
    nixpkgs-master.url = "github:NixOS/nixpkgs/master";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs =
    {
      self,
      nixpkgs,
      nixpkgs-stable,
      nixpkgs-master,
      flake-utils,
      ...
    }@inputs:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs { inherit system; };
        pkgs-stable = import nixpkgs-stable { inherit system; };
        pkgs-master = import nixpkgs-master { inherit system; };
        pkgs-old = pkgs-stable;

        finixPkg = pkgs.rustPlatform.buildRustPackage {
          pname = "finix";
          version = "0.1.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
        };
      in
      {
        packages = {
          default = finixPkg;
          finix = finixPkg;
        };

        devShells.default = pkgs.mkShell {
          packages = with pkgs; [
            rustc
            cargo
            rust-analyzer
            clippy
            rustfmt
            pkg-config
          ];
        };
      }
    )
    // {
      nixosModules.default =
        {
          config,
          pkgs,
          lib,
          inputs,
          pkgs-stable,
          pkgs-master,
          pkgs-old,
          ...
        }:
        let
          cfg = config.programs.finix;
          finixPkg = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        in
        {
          options = {
            programs.finix = {
              enable = lib.mkEnableOption "Finix TUI dla powłoki fish";

              package = lib.mkOption {
                type = lib.types.package;
                default = finixPkg;
                description = "Pakiet aplikacji Finix z flake.";
              };

              declarativeConfig = lib.mkOption {
                type = lib.types.nullOr lib.types.lines;
                default = null;
                description = "Opcjonalna deklaratywna treść pliku config.toml dla Finix.";
              };
            };
          };

          config = lib.mkIf cfg.enable {
            programs.fish.enable = true;

            environment.systemPackages = [
              cfg.package
            ];

            environment.etc."finix/config.toml" = lib.mkIf (cfg.declarativeConfig != null) {
              text = cfg.declarativeConfig;
              mode = "0644";
            };
          };
        };
    };
}