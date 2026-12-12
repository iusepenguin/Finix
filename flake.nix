{
  description = "Natywna aplikacja TUI do grupowania aliasow, skryptow i funkcji fish";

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
        pname = "fish-tui";
        version = "0.1.0";
        src = ./.;

        cargoLock = {
          lockFile = ./Cargo.lock;
        };

        nativeBuildInputs = with pkgs; [
          pkg-config
          makeWrapper
        ];

        # Wpinamy fish do PATH binarki przez wrapProgram, aby tryb capture i interactive
        # zawsze znalazł powłokę fish niezależnie od czystego środowiska systemd/exec.
        buildInputs = with pkgs; [
          fish
        ];

        postInstall = ''
          wrapProgram $out/bin/fish-tui \
            --prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.fish ]}
        '';

        meta = with pkgs.lib; {
          description = "Natywna aplikacja TUI dla powłoki fish oparta na pliku TOML";
          license = licenses.mit;
          platforms = platforms.linux;
          mainProgram = "fish-tui";
        };
      };
    };
}
