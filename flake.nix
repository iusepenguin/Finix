{
  description = "fish TUI";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [
          rustc
          cargo
          rust-analyzer
          clippy
          rustfmt
          fish
        ];

        RUST_SRC_PATH = "${pkgs.rust.packages.stable.rustPlatform.rustLibSrc}";
      };

      packages.${system}.default = pkgs.rustPlatform.buildRustPackage {
        pname = "finix";
        version = "0.1.0";
        src = ./.;

        cargoLock = {
          lockFile = ./Cargo.lock;
        };

        nativeBuildInputs = with pkgs; [
          pkg-config
          makeWrapper
        ];

        buildInputs = with pkgs; [
          fish
        ];

        postInstall = ''
          wrapProgram $out/bin/finix \
            --prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.fish ]}
        '';

        meta = with pkgs.lib; {
          description = "fish TUI";
          license = licenses.mit;
          platforms = platforms.linux;
          mainProgram = "finix";
        };
      };
    };
}
