{
  description = "Quickpost CLI, GPUI composer, and JavaScript adapters";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f (import nixpkgs { inherit system; }));
    in {
      packages = forAllSystems (pkgs: let
        quickpost = pkgs.callPackage ./nix/package.nix { };
      in {
        default = quickpost;
        inherit quickpost;
      });

      homeManagerModules.default = import ./nix/home.nix self;
    };
}
