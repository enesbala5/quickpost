{
  description = "Quickpost CLI, GPUI composer, and JavaScript adapters";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  # Consumers can override this input with their own list of Linux systems.
  inputs.systems.url = "github:nix-systems/default-linux";

  outputs = { self, nixpkgs, systems }:
    let
      forAllSystems = f: nixpkgs.lib.genAttrs (import systems) (system: f (import nixpkgs { inherit system; }));
    in {
      packages = forAllSystems (pkgs: let
        quickpost = pkgs.callPackage ./nix/package.nix { };
      in {
        default = quickpost;
        inherit quickpost;
      });

      homeManagerModules.default = ./nix/home.nix;
    };
}
